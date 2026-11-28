use super::*;
use crate::controls::{Button, Input, readable};
use gpui_component::{
    ActiveTheme, Disableable, Sizable,
    button::ButtonVariants,
    menu::{DropdownMenu, PopupMenuItem},
    scroll::{Scrollable, ScrollableElement, Scrollbar},
};

fn row() -> Div {
    div().flex().items_center().gap_2()
}
fn column() -> Div {
    div().flex().flex_col()
}
fn grouped_count(value: usize) -> String {
    let mut digits = value.to_string();
    let length = digits.len();
    for offset in (3..length).step_by(3) {
        digits.insert(length - offset, ',');
    }
    digits
}

fn heading(label: impl Into<SharedString>) -> Div {
    let label = label.into();
    div()
        .text_size(px(23.))
        .line_height(px(29.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(readable(format!("heading-{label}"), label))
}
fn caption(label: impl Into<SharedString>, cx: &App) -> Div {
    let value = label.into();
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(readable(format!("caption-{value}"), value))
}
#[track_caller]
fn scroller(id: &'static str) -> Scrollable<Stateful<Div>> {
    column().id(id).flex_1().min_h_0().overflow_y_scrollbar()
}
fn section(label: impl Into<SharedString>, cx: &App) -> Div {
    let label = label.into();
    div()
        .px_3()
        .py_2()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(15.))
        .text_color(cx.theme().foreground)
        .child(readable(format!("heading-{label}"), label))
}
fn empty(title: &str, help: &str, cx: &App) -> Div {
    column()
        .p_6()
        .gap_2()
        .child(heading(title.to_owned()))
        .child(caption(help.to_owned(), cx))
}
fn list_style(selected: bool, cx: &App) -> gpui_component::button::ButtonCustomVariant {
    gpui_component::button::ButtonCustomVariant::new(cx)
        .color(if selected {
            cx.theme().accent
        } else {
            cx.theme().transparent
        })
        .hover(cx.theme().accent)
        .active(cx.theme().accent)
}
fn file_status(change: char, cx: &App) -> (&'static str, Hsla) {
    let theme = cx.theme();
    let dark = theme.is_dark();
    let amber = rgb(if dark { 0xefc778 } else { 0x75500a }).into();
    let blue = rgb(if dark { 0xa0caf8 } else { 0x235680 }).into();
    match change {
        'D' => ("Deleted", theme.danger),
        '?' => ("New", theme.success),
        'A' => ("Added", theme.success),
        'M' => ("Modified", amber),
        'T' => ("Type change", amber),
        'R' => ("Renamed", blue),
        'C' => ("Copied", blue),
        'U' => (
            "Conflict",
            rgb(if dark { 0xebbcf2 } else { 0x703377 }).into(),
        ),
        _ => ("Changed", theme.foreground),
    }
}
fn diff_colors(prefix: char, cx: &App) -> (Hsla, Hsla) {
    let dark = cx.theme().is_dark();
    let (background, foreground) = match (prefix, dark) {
        ('+', false) => (0xe2f4e8, 0x115a35),
        ('-', false) => (0xfae7e7, 0x832d37),
        ('+', true) => (0x1d342c, 0xb0dfbd),
        ('-', true) => (0x33282d, 0xefbdc0),
        ('@', _) => return (cx.theme().muted, cx.theme().muted_foreground),
        _ => return (cx.theme().background, cx.theme().foreground),
    };
    (rgb(background).into(), rgb(foreground).into())
}

impl GitDesk {
    fn action(
        &self,
        button_id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        primary: bool,
        disabled: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        let disabled = disabled || self.busy;
        let label = label.into();
        let button = Button::new(button_id)
            .named(label.clone())
            .with_size(px(36.))
            .h(px(36.))
            .px_3()
            .disabled(disabled);
        let button = if primary {
            let color = if disabled {
                cx.theme().muted_foreground
            } else {
                cx.theme().primary_foreground
            };
            button.primary().child(
                div()
                    .text_color(color)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
        } else {
            button
                .custom(
                    gpui_component::button::ButtonCustomVariant::new(cx)
                        .color(cx.theme().background)
                        .border(cx.theme().border)
                        .hover(cx.theme().secondary_hover)
                        .active(cx.theme().secondary_hover),
                )
                .label(label)
        };
        button.on_click(cx.listener(move |app, _, window, cx| action(app, window, cx)))
    }

    fn git_button(
        &self,
        key: impl Into<SharedString>,
        label: &str,
        args: Vec<String>,
        confirm: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Button {
        self.action(
            key,
            label.to_owned(),
            false,
            false,
            cx,
            move |app, window, cx| {
                if let Some(prompt) = confirm {
                    app.confirm(prompt, args.clone(), window, cx);
                } else {
                    app.command(args.clone(), "Running Git…", window, cx);
                }
            },
        )
    }

    fn navigation(&self, cx: &mut Context<Self>) -> Div {
        let mut tabs = row()
            .h(px(43.))
            .px_4()
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border);
        for page in [
            Page::Changes,
            Page::History,
            Page::PullRequests,
            Page::Settings,
        ] {
            if page == Page::Settings {
                tabs = tabs.child(div().flex_1());
            }
            let active = self.page == page;
            let color = if active {
                cx.theme().foreground
            } else {
                cx.theme().muted_foreground
            };
            tabs = tabs.child(
                Button::new(page.label())
                    .named(page.label())
                    .selection(active)
                    .custom(list_style(active, cx))
                    .h(px(30.))
                    .px_3()
                    .disabled(self.busy)
                    .child(
                        row().gap_2().child(icons::navigation(page, color)).child(
                            div()
                                .text_sm()
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .child(page.label()),
                        ),
                    )
                    .on_click(cx.listener(move |app, _, w, cx| app.navigate(page, w, cx))),
            );
        }
        tabs
    }

    fn toolbar(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let mut bar = row()
            .h(px(57.))
            .px_4()
            .gap_3()
            .flex_shrink_0()
            .bg(cx.theme().muted)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(row().gap_2().child(icons::mark()).when(
                !compact || self.repo.is_none(),
                |brand| {
                    brand.child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("GitDesk"),
                    )
                },
            ));
        let Some(repo) = &self.repo else {
            let next = if self.page == Page::Settings {
                Page::Repositories
            } else {
                Page::Settings
            };
            return bar.child(div().flex_1()).child(
                self.action(
                    next.label(),
                    next.label(),
                    false,
                    false,
                    cx,
                    move |app, w, cx| app.navigate(next, w, cx),
                )
                .ghost(),
            );
        };
        let name = repo
            .root
            .file_name()
            .unwrap_or(repo.root.as_os_str())
            .to_string_lossy();
        for (page, label, value) in [
            (Page::Repositories, "Current repository", name.as_ref()),
            (Page::Branches, "Current branch", repo.branch.as_str()),
        ] {
            bar = bar
                .child(div().w(px(1.)).h(px(28.)).bg(cx.theme().border))
                .child(
                    Button::new(page.label())
                        .named(format!("{label}: {value}"))
                        .selection(self.page == page)
                        .custom(list_style(self.page == page, cx))
                        .disabled(self.busy)
                        .h(px(45.))
                        .max_w(px(if compact { 185. } else { 255. }))
                        .px_2()
                        .child(if page == Page::Repositories {
                            icons::glyph(icons::Glyph::Repository, cx.theme().muted_foreground)
                                .into_any_element()
                        } else {
                            icons::navigation(page, cx.theme().muted_foreground).into_any_element()
                        })
                        .child(
                            column()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(value.to_owned()),
                                ),
                        )
                        .on_click(cx.listener(move |app, _, w, cx| app.navigate(page, w, cx))),
                );
        }
        bar = bar.child(div().flex_1());
        if repo.origin.is_some() || !repo.upstream.is_empty() || !repo.remote.is_empty() {
            let (icon, label) = if repo.behind > 0 && repo.ahead == 0 {
                (
                    icons::Glyph::Pull,
                    format!(
                        "Pull {} {}",
                        repo.behind,
                        if repo.behind == 1 {
                            "commit"
                        } else {
                            "commits"
                        }
                    ),
                )
            } else if repo.ahead > 0 && repo.behind == 0 {
                (
                    icons::Glyph::Push,
                    format!(
                        "Push {} {}",
                        repo.ahead,
                        if repo.ahead == 1 { "commit" } else { "commits" }
                    ),
                )
            } else {
                (icons::Glyph::Fetch, "Fetch remote".into())
            };
            bar = bar.child(
                Button::new("sync")
                    .named(label.clone())
                    .ghost()
                    .disabled(self.busy)
                    .h(px(36.))
                    .child(icons::glyph(icon, cx.theme().muted_foreground))
                    .child(label)
                    .on_click(cx.listener(move |app, _, w, cx| match icon {
                        icons::Glyph::Pull => {
                            app.command(words(&["pull", "--ff-only"]), "Pulling commits…", w, cx)
                        }
                        icons::Glyph::Push => app.push(w, cx),
                        _ => app.command(words(&["fetch", "--all", "--prune"]), "Fetching…", w, cx),
                    })),
            );
        }
        bar.child(
            self.action(
                "repo-actions",
                "Repository actions",
                false,
                false,
                cx,
                |app, _, cx| {
                    app.show_repo_actions = !app.show_repo_actions;
                    cx.notify();
                },
            )
            .ghost()
            .small(),
        )
    }

    fn repository_actions(&self, cx: &mut Context<Self>) -> Div {
        let mut menu = column()
            .absolute()
            .top(px(50.))
            .right(px(12.))
            .w(px(212.))
            .p_1()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(7.))
            .shadow_md()
            .occlude();
        for (id, label) in [
            ("fetch", "Fetch remote"),
            ("pull", "Pull commits"),
            ("push", "Push commits"),
            ("refresh", "Refresh local changes"),
            ("open", "Open another folder"),
        ] {
            let remote = matches!(id, "fetch" | "pull" | "push");
            let has_remote = self.repo.as_ref().is_some_and(|r| {
                r.origin.is_some() || !r.upstream.is_empty() || !r.remote.is_empty()
            });
            menu = menu.child(
                self.action(
                    id,
                    label,
                    false,
                    remote && !has_remote,
                    cx,
                    move |app, w, cx| {
                        app.show_repo_actions = false;
                        match id {
                            "fetch" => app.command(
                                words(&["fetch", "--all", "--prune"]),
                                "Fetching…",
                                w,
                                cx,
                            ),
                            "pull" => app.command(
                                words(&["pull", "--ff-only"]),
                                "Pulling commits…",
                                w,
                                cx,
                            ),
                            "push" => app.push(w, cx),
                            "refresh" => app.refresh(w, cx),
                            _ => app.choose_folder(w, cx),
                        }
                        cx.notify();
                    },
                )
                .ghost()
                .justify_start()
                .w_full(),
            );
        }
        if self.repo.as_ref().is_some_and(|r| r.origin.is_none()) {
            menu = menu.child(
                self.action(
                    "publish-repo",
                    "Publish repository…",
                    false,
                    false,
                    cx,
                    |app, w, cx| {
                        app.show_repo_actions = false;
                        app.publish(w, cx);
                    },
                )
                .ghost()
                .justify_start()
                .w_full(),
            );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(div().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _, _, cx| {
                    app.show_repo_actions = false;
                    cx.notify();
                }),
            ))
            .child(menu)
    }

    fn form_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let form = self.form.as_ref()?;
        if matches!(form, Form::Clone) && self.page == Page::Repositories {
            let border = cx.theme().border;
            let mut contents = column()
                .p_5()
                .gap_4()
                .child(
                    row()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(24.))
                                .font_weight(FontWeight::BOLD)
                                .child("Clone repository"),
                        )
                        .child(
                            self.action("close-clone", "Close", false, false, cx, |app, w, cx| {
                                app.dismiss_form(w, cx)
                            })
                            .small()
                            .h(px(28.))
                            .ghost(),
                        ),
                )
                .child(
                    row().gap_0().children(
                        [
                            (CloneSource::GitHub, "GitHub"),
                            (CloneSource::Enterprise, "Enterprise"),
                            (CloneSource::Url, "URL"),
                        ]
                        .into_iter()
                        .map(|(source, label)| {
                            self.action(
                                format!("clone-{label}"),
                                label,
                                false,
                                false,
                                cx,
                                move |app, w, cx| app.change_clone_source(source, w, cx),
                            )
                            .when(self.clone_source == source, |b| {
                                b.custom(list_style(true, cx))
                            })
                            .flex_1()
                        }),
                    ),
                )
                .when(self.clone_source == CloneSource::Enterprise, |pane| {
                    pane.child(
                        row()
                            .child(div().flex_1().min_w_0().child(
                                Input::new(&self.clone_host, "Enterprise host").disabled(self.busy),
                            ))
                            .child(self.action(
                                "load-host",
                                "Load repositories",
                                false,
                                false,
                                cx,
                                |app, w, cx| app.load_clone_repos(w, cx),
                            )),
                    )
                })
                .when(self.clone_source == CloneSource::Url, |pane| {
                    pane.child(
                        column()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Repository URL"),
                            )
                            .child(
                                Input::new(&self.field, form.fields().0)
                                    .h(px(38.))
                                    .disabled(self.busy),
                            ),
                    )
                })
                .when(self.clone_source != CloneSource::Url, |pane| {
                    let query = self.clone_search.read(cx).value().to_lowercase();
                    let selected = self.field.read(cx).value();
                    let mut list = column()
                        .id("clone-picker")
                        .flex_shrink_0()
                        .overflow_y_scrollbar()
                        .h_auto();
                    let mut count = 0;
                    for (ix, (name, url)) in self
                        .clone_repos
                        .iter()
                        .enumerate()
                        .filter(|(_, (name, _))| name.to_lowercase().contains(&query))
                    {
                        count += 1;
                        let target = url.clone();
                        list = list.child(
                            self.action(
                                format!("clone-choice-{ix}"),
                                name.clone(),
                                false,
                                false,
                                cx,
                                move |app, w, cx| {
                                    app.field.update(cx, |input, cx| {
                                        input.set_value(target.clone(), w, cx)
                                    });
                                    cx.notify();
                                },
                            )
                            .custom(list_style(selected.as_ref() == url, cx))
                            .justify_start()
                            .w_full(),
                        );
                    }
                    pane.child(
                        Input::new(&self.clone_search, "Find a repository")
                            .prefix(icons::search(cx.theme().muted_foreground)),
                    )
                    .child(list.h(px((count as f32 * 36.).min(144.))))
                    .when(self.error, |pane| {
                        pane.child(caption(self.status.clone(), cx))
                    })
                })
                .child(
                    column()
                        .gap_2()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Local path"))
                        .child(
                            Input::new(&self.field2, form.fields().1.unwrap_or("Local path"))
                                .h(px(38.))
                                .disabled(self.busy),
                        ),
                );
            contents = contents.child(
                row()
                    .justify_end()
                    .border_t_1()
                    .border_color(border)
                    .pt_3()
                    .child(
                        self.action("cancel-clone", "Cancel", false, false, cx, |app, w, cx| {
                            app.dismiss_form(w, cx)
                        }),
                    )
                    .child(self.action(
                        "submit-clone",
                        "Clone",
                        true,
                        self.clone_source != CloneSource::Url
                            && self.field.read(cx).value().is_empty(),
                        cx,
                        |app, w, cx| app.apply_form(w, cx),
                    )),
            );
            return Some(contents);
        }

        let (label, second) = form.fields();
        let mut form_row = row().items_end().child(
            column()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(caption(label, cx))
                .child(
                    Input::new(&self.field, form.fields().0)
                        .h(px(38.))
                        .disabled(self.busy),
                ),
        );
        if let Some(label) = second {
            form_row = form_row.child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(caption(label, cx))
                    .child(
                        Input::new(&self.field2, form.fields().1.unwrap_or("Local path"))
                            .h(px(38.))
                            .disabled(self.busy),
                    ),
            );
        }
        Some(
            column()
                .px_4()
                .py_3()
                .gap_2()
                .bg(cx.theme().muted)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().font_weight(FontWeight::SEMIBOLD).child(form.title()))
                .child(
                    form_row
                        .child(self.action(
                            "form-cancel",
                            "Cancel",
                            false,
                            false,
                            cx,
                            |app, w, cx| app.dismiss_form(w, cx),
                        ))
                        .child(self.action(
                            "form-submit",
                            form.title(),
                            true,
                            false,
                            cx,
                            |app, w, cx| app.apply_form(w, cx),
                        )),
                ),
        )
    }

    fn repositories(&self, cx: &mut Context<Self>) -> Div {
        let first_run = self.recent.is_empty();
        let actions = row()
            .gap_2()
            .child(self.action(
                "add-local",
                "Open a folder…",
                first_run,
                false,
                cx,
                |app, w, cx| app.choose_folder(w, cx),
            ))
            .child(self.action(
                "clone-repo",
                "Clone repository…",
                false,
                false,
                cx,
                |app, w, cx| app.open_form(Form::Clone, w, cx),
            ))
            .child(
                self.action(
                    "create-repo",
                    "Create new…",
                    false,
                    false,
                    cx,
                    |app, w, cx| app.open_form(Form::NewRepository, w, cx),
                )
                .ghost(),
            );
        let mut body = column()
            .w_full()
            .max_w(px(832.))
            .h_full()
            .min_h_0()
            .px_6()
            .pt_8()
            .pb_4()
            .gap_4()
            .child(heading(if first_run {
                "Open a repository"
            } else {
                "Your repositories"
            }));
        if first_run {
            return column().size_full().items_center().child(body
                .child(caption("Open a project from your computer, or clone one from GitHub to start reviewing changes.", cx))
                .child(actions));
        }
        let search = self.filter.read(cx).value().to_lowercase();
        let mut list = scroller("recent-repositories");
        let mut matches = 0;
        body = body.child(actions);
        for (ix, path) in self.recent.iter().enumerate() {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            let location = path.display().to_string();
            if !name.to_lowercase().contains(&search) && !location.to_lowercase().contains(&search)
            {
                continue;
            }
            matches += 1;
            let resume = ix == 0 && search.is_empty();
            let short_location = if location.chars().count() > 62 {
                path.ancestors()
                    .nth(2)
                    .and_then(|base| path.strip_prefix(base).ok())
                    .map(|tail| format!("…{}{}", std::path::MAIN_SEPARATOR, tail.display()))
                    .unwrap_or_else(|| location.clone())
            } else {
                location.clone()
            };
            let folder = path.clone();
            let current = self.repo.as_ref().is_some_and(|repo| repo.root == *path);
            let label = if current {
                "Review changes"
            } else if resume {
                "Resume work"
            } else {
                "Open"
            };
            let open = self
                .action(
                    format!("recent-{ix}"),
                    label,
                    resume,
                    false,
                    cx,
                    move |app, w, cx| {
                        if app.root().as_ref() == Some(&folder) {
                            app.navigate(Page::Changes, w, cx);
                        } else {
                            app.open(folder.clone(), w, cx);
                        }
                    },
                )
                .tooltip(location)
                .named(format!("{label} in {name}"));
            let item = row()
                .w_full()
                .min_w_0()
                .gap_3()
                .h(px(if resume { 84. } else { 61. }))
                .px_3()
                .when(resume, |r| r.bg(cx.theme().muted).rounded(px(7.)))
                .child(icons::navigation(
                    Page::Repositories,
                    cx.theme().muted_foreground,
                ))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(short_location),
                        ),
                )
                .child(if resume { open } else { open.ghost() });
            if resume {
                body = body.child(
                    column()
                        .mt_3()
                        .gap_2()
                        .child(caption("Last opened", cx))
                        .child(item),
                );
            } else {
                list = list.child(item);
            }
        }
        if matches == 0 {
            list = list.child(empty(
                "No matching repositories",
                "Try another name or folder path.",
                cx,
            ));
        }
        if self.recent.len() > 1 || !search.is_empty() {
            body = body
                .child(
                    row()
                        .mt_3()
                        .justify_between()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(
                            if search.is_empty() {
                                "Other repositories"
                            } else {
                                "Search results"
                            },
                        ))
                        .when(self.recent.len() > 1 || !search.is_empty(), |r| {
                            r.child(
                                div().w(px(230.)).child(
                                    Input::new(&self.filter, "Search repositories")
                                        .prefix(icons::search(cx.theme().muted_foreground)),
                                ),
                            )
                        }),
                )
                .child(
                    column()
                        .flex_1()
                        .min_h_0()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(list),
                );
        }
        column().size_full().items_center().child(body)
    }

    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = window.prompt(PromptLevel::Warning, "Publish this repository to GitHub?",
            Some("GitHub CLI will create a private repository on your account and push the current branch."),
            &["Cancel", "Publish privately"], cx);
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(1) = choice.await {
                let _ = view.update_in(cx, |app, w, cx| {
                    app.mutate("Publishing private repository…", w, cx, |path| {
                        git::run(
                            "gh",
                            path,
                            &[
                                "repo",
                                "create",
                                "--private",
                                "--source",
                                ".",
                                "--remote",
                                "origin",
                                "--push",
                            ],
                        )
                    })
                });
            }
        })
        .detach();
    }

    fn file_row(
        &self,
        files: &git::ChangedFiles,
        entry: git::FileRow,
        cx: &mut Context<Self>,
    ) -> Div {
        let git::FileRow { index, staged } = entry;
        let file = &files.entries[index];
        let is_selected = self
            .current_file
            .as_ref()
            .is_some_and(|(f, s)| *s == staged && f.path == file.path);
        let conflict = file.has_conflict();
        let mixed = !conflict && file.has_staged() && file.has_work();
        let selection = file.clone();
        let path = file.path.clone();
        let stage = Button::new(format!("stage-{staged}-{}", file.path))
            .checked(staged)
            .ghost()
            .w(px(30.))
            .h(px(32.))
            .p_0()
            .tooltip(format!(
                "{} {}",
                if staged { "Unstage" } else { "Stage" },
                file.path
            ))
            .disabled(self.busy || conflict)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if staged {
                        cx.theme().ring
                    } else {
                        cx.theme().muted_foreground
                    })
                    .when(staged, |d| {
                        d.bg(cx.theme().primary).child(icons::glyph(
                            icons::Glyph::Check,
                            cx.theme().primary_foreground,
                        ))
                    }),
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                let path = path.clone();
                app.mutate(
                    if staged {
                        "Unstaging file…"
                    } else {
                        "Staging file…"
                    },
                    window,
                    cx,
                    move |root| {
                        if staged {
                            git::unstage(root, &path)
                        } else {
                            git::git(root, &["add", "--", &path])
                        }
                    },
                );
            }));
        let (folder, filename) = file
            .path
            .rsplit_once('/')
            .unwrap_or(("", file.path.as_str()));
        let change = if conflict {
            'U'
        } else if staged {
            file.index
        } else {
            file.work_tree
        };
        let (status, color) = file_status(change, cx);
        let layer = if staged { "Staged" } else { "Unstaged" };
        let click = Button::new(format!("file-{staged}-{index}"))
            .tooltip(file.path.clone())
            .named(if mixed {
                format!("{}, {status}, {layer}", file.path)
            } else {
                format!("{}, {status}", file.path)
            })
            .disabled(self.busy)
            .custom(list_style(is_selected, cx))
            .justify_start()
            .h(px(if folder.is_empty() { 35. } else { 46. }))
            .child(
                column()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(filename.to_owned()),
                    )
                    .when(!folder.is_empty(), |c| {
                        c.child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(folder.to_owned()),
                        )
                    }),
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.select_file(selection.clone(), staged, window, cx)
            }));
        div().w_full().pl_2().pr_4().child(
            row()
                .w_full()
                .px_1()
                .h(px(46.))
                .when(is_selected, |r| r.bg(cx.theme().accent))
                .rounded(px(4.))
                .gap_0()
                .child(stage)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(click.w_full().px_1()),
                )
                .child(
                    column()
                        .flex_shrink_0()
                        .items_end()
                        .pl_1()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(color.opacity(0.12))
                                .text_color(color)
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(status),
                        )
                        .when(mixed, |c| {
                            c.child(caption(layer, cx).text_size(px(12.)).line_height(px(16.)))
                        }),
                ),
        )
    }

    fn changes(&self, repo: &git::Snapshot, viewport: Size<Pixels>, cx: &mut Context<Self>) -> Div {
        let staged_count = repo.files.staged_count;
        let title = if repo.operation.is_some() {
            format!("{} unresolved", repo.files.conflict_count)
        } else {
            format!(
                "{} files  ·  {} staged",
                grouped_count(repo.files.entries.len()),
                grouped_count(staged_count)
            )
        };
        let count = repo.files.visible().len();
        let mut files = column()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(section(title, cx));
        if count == 0 {
            files = files.child(section(
                if repo.files.entries.is_empty() {
                    "Working tree clean"
                } else {
                    "No matching files"
                },
                cx,
            ));
        } else {
            let render = cx.processor(|app, range: std::ops::Range<usize>, _, cx| {
                let Some(repo) = app.repo.as_ref() else {
                    return Vec::new();
                };
                repo.files
                    .visible()
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .map(|&row| app.file_row(&repo.files, row, cx))
                    .collect()
            });
            files = files.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        uniform_list("working-files", count, render)
                            .track_scroll(self.file_scroll.clone())
                            .size_full(),
                    )
                    .vertical_scrollbar(&self.file_scroll),
            );
        }
        let short = viewport.height < px(740.);
        let narrow = viewport.width < px(1080.);
        let expanded = self.more_commit;
        let mut commit = column()
            .p_3()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .when(repo.operation.is_none(), |panel| {
                panel
                    .child(
                        row()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(readable("commit-label", "Commit message")),
                            )
                            .child(
                                self.action(
                                    "commit-options",
                                    if expanded { "Fewer options" } else { "Options" },
                                    false,
                                    false,
                                    cx,
                                    |app, _, cx| {
                                        app.more_commit = !app.more_commit;
                                        cx.notify();
                                    },
                                )
                                .ghost()
                                .small()
                                .h(px(26.))
                                .px_1(),
                            ),
                    )
                    .child(
                        Input::new(&self.message, "Commit summary")
                            .h(px(38.))
                            .disabled(self.busy),
                    )
                    .when(expanded, |panel| {
                        panel
                            .when(self.show_coauthor, |panel| {
                                panel.child(div().child("Co-author")).child(
                                    Input::new(&self.coauthor, "Co-author")
                                        .h(px(38.))
                                        .disabled(self.busy),
                                )
                            })
                            .when(!self.show_coauthor, |panel| {
                                panel.child(
                                    self.action(
                                        "add-coauthor",
                                        "Add co-author",
                                        false,
                                        false,
                                        cx,
                                        |app, w, cx| {
                                            app.show_coauthor = true;
                                            app.coauthor.focus_handle(cx).focus(w);
                                            cx.notify();
                                        },
                                    )
                                    .ghost()
                                    .justify_start()
                                    .px_0(),
                                )
                            })
                            .child(div().child("Description"))
                            .child(
                                Input::new(&self.description, "Description")
                                    .h(px(76.))
                                    .disabled(self.busy),
                            )
                    })
            });
        if let Some(operation) = repo.operation {
            commit = commit
                .child(caption(format!("{operation} in progress"), cx))
                .child(self.operation_actions(operation, repo, cx));
        } else {
            commit = commit
                .child(
                    self.action(
                        "commit",
                        format!("Commit to {}", repo.branch),
                        true,
                        staged_count == 0 || self.message.read(cx).value().trim().is_empty(),
                        cx,
                        |app, w, cx| app.commit(false, w, cx),
                    )
                    .w_full(),
                )
                .when(expanded, |panel| {
                    panel.child(
                        row()
                            .flex_wrap()
                            .child(self.action(
                                "amend",
                                "Amend last",
                                false,
                                repo.commits.is_empty()
                                    || !repo.upstream.is_empty() && repo.ahead == 0,
                                cx,
                                |app, w, cx| app.commit(true, w, cx),
                            ))
                            .child(self.git_button(
                                "save-stash",
                                "Stash changes",
                                words(&["stash", "push", "--include-untracked"]),
                                Some("Save the working changes to a stash?"),
                                cx,
                            )),
                    )
                });
        }
        let pane = column()
            .w(px(if narrow { 260. } else { 305. }))
            .bg(cx.theme().muted)
            .flex_shrink_0()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                column()
                    .when(short, |p| p.gap_2().p_2())
                    .when(!short, |p| p.gap_3().p_4())
                    .child(heading(if repo.operation.is_some() {
                        "Resolve conflicts"
                    } else {
                        "Changed files"
                    }))
                    .when(
                        !short && repo.operation.is_none() && !repo.files.entries.is_empty(),
                        |pane| {
                            pane.child(caption("Check the files to include in your commit.", cx))
                        },
                    )
                    .child(
                        Input::new(&self.filter, format!("Filter {}", self.page.label()))
                            .h(px(38.))
                            .prefix(icons::search(cx.theme().muted_foreground)),
                    ),
            )
            .child(files)
            .child(
                column()
                    .id("commit-composer")
                    .flex_shrink_0()
                    .when(short, |c| {
                        c.max_h(viewport.height * if expanded { 0.47 } else { 0.40 })
                    })
                    .overflow_y_scrollbar()
                    .h_auto()
                    .child(commit),
            );
        div().flex().flex_1().min_h_0().child(pane).child(
            column()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .when(narrow, |p| p.p_2().gap_1())
                .when(!narrow, |p| p.p_4().gap_2())
                .child(self.change_details(narrow, cx)),
        )
    }

    fn operation_actions(
        &self,
        operation: &str,
        repo: &git::Snapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let command = operation.to_lowercase();
        let cont = command.clone();
        let mut actions = row()
            .flex_wrap()
            .child(self.git_button(
                "abort",
                "Abort",
                vec![command.clone(), "--abort".into()],
                Some("Abort the current Git operation?"),
                cx,
            ))
            .child(self.action(
                "continue",
                "Continue",
                true,
                repo.files.conflict_count != 0,
                cx,
                move |app, w, cx| {
                    let cont = cont.clone();
                    app.mutate("Continuing…", w, cx, move |root| {
                        git::git(root, &["-c", "core.editor=true", &cont, "--continue"])
                    });
                },
            ));
        if operation != "Merge" {
            actions = actions.child(self.git_button(
                "skip",
                "Skip",
                vec![command, "--skip".into()],
                Some("Skip the current commit?"),
                cx,
            ));
        }
        actions
    }

    fn change_details(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let Some((file, staged)) = &self.current_file else {
            if self
                .repo
                .as_ref()
                .is_some_and(|r| r.files.entries.is_empty())
            {
                return column()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .gap_3()
                    .child(heading("No local changes"))
                    .child(caption(
                        "Edits you make in this folder will appear here.",
                        cx,
                    ))
                    .child(self.action(
                        "clean-history",
                        "View commit history",
                        false,
                        false,
                        cx,
                        |app, w, cx| app.navigate(Page::History, w, cx),
                    ));
            }
            return div().flex_1().child(empty(
                "Review changes",
                "Select a changed file to review its diff.",
                cx,
            ));
        };
        let file = file.clone();
        let staged = *staged;
        let whitespace_file = file.clone();
        let status = if staged { file.index } else { file.work_tree };
        let (folder, filename) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        let one_sided = self.details.patch.binary || matches!(status, 'A' | 'D' | '?');
        let split = !one_sided
            && if narrow {
                self.compact_split
            } else {
                self.split
            };
        let mut toolbar = row()
            .flex_wrap()
            .py_2()
            .gap_2()
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(if narrow { 20. } else { 24. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(readable("selected-filename", filename.to_owned())),
                    )
                    .when(!folder.is_empty(), |p| {
                        p.child(
                            div()
                                .truncate()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(folder.to_owned()),
                        )
                    })
                    .child(caption(
                        match (status, staged) {
                            ('D', true) => "Staged deletion",
                            ('D', false) => "Deleted file",
                            ('A', true) => "Staged addition",
                            ('?', _) => "Untracked file",
                            (_, true) => "Staged changes",
                            _ => "Working tree changes",
                        },
                        cx,
                    )),
            )
            .when(!file.has_conflict(), |bar| {
                bar.child(
                    self.action(
                        "diff-options",
                        if self.show_diff_options {
                            "Close options"
                        } else {
                            "Diff options"
                        },
                        false,
                        false,
                        cx,
                        |app, _, cx| {
                            app.show_diff_options = !app.show_diff_options;
                            cx.notify();
                        },
                    )
                    .ghost()
                    .small(),
                )
            });
        let options = self.show_diff_options.then(|| {
            row()
                .flex_wrap()
                .gap_1()
                .pb_2()
                .when(!one_sided, |r| {
                    r.child(
                        self.action("unified", "Unified", false, false, cx, move |app, _, cx| {
                            if narrow {
                                app.compact_split = false;
                            } else {
                                app.split = false;
                            }
                            cx.notify();
                        })
                        .custom(list_style(!split, cx))
                        .selection(!split),
                    )
                    .child(
                        self.action("split", "Split", false, false, cx, move |app, _, cx| {
                            if narrow {
                                app.compact_split = true;
                            } else {
                                app.split = true;
                            }
                            cx.notify();
                        })
                        .custom(list_style(split, cx))
                        .selection(split),
                    )
                })
                .child(self.action(
                    "whitespace",
                    if self.whitespace {
                        "Show whitespace"
                    } else {
                        "Ignore whitespace"
                    },
                    false,
                    false,
                    cx,
                    move |app, w, cx| {
                        app.whitespace = !app.whitespace;
                        app.select_file(whitespace_file.clone(), staged, w, cx);
                    },
                ))
        });
        if self.details.title.is_empty() {
            toolbar = toolbar.child(self.action("load-diff", "Load diff", false, false, cx, {
                let file = file.clone();
                move |app, w, cx| app.select_file(file.clone(), staged, w, cx)
            }));
        }
        if file.has_conflict() {
            let path = file.path.clone();
            let mark = path.clone();
            toolbar = toolbar
                .child(self.action(
                    "mark-resolved",
                    "Mark resolved",
                    true,
                    false,
                    cx,
                    move |app, w, cx| {
                        app.confirm(
                            "Stage this file as resolved? Check it for conflict markers first.",
                            words(&["add", "--", &mark]),
                            w,
                            cx,
                        );
                    },
                ))
                .child(self.action(
                    "reveal-conflict",
                    if self.editor.is_some() {
                        "Open in editor"
                    } else {
                        "Open file"
                    },
                    false,
                    false,
                    cx,
                    move |app, w, cx| {
                        let path = path.clone();
                        if app.editor.is_some()
                            && let Some(root) = app.root()
                        {
                            app.launch_editor(root.join(&path), w, cx);
                            return;
                        }
                        app.external("Opening file…", w, cx, move |root| {
                            open_local(&root.join(path))
                        });
                    },
                ));
        }
        if let Some((ours, theirs)) = &self.details.conflict {
            let rebasing = self.repo.as_ref().and_then(|repo| repo.operation) == Some("Rebase");
            let sides = [
                (
                    "conflict-current",
                    if rebasing {
                        "Rebase target"
                    } else {
                        "Current branch"
                    },
                    ours,
                ),
                (
                    "conflict-incoming",
                    if rebasing {
                        "Replayed commit"
                    } else {
                        "Incoming changes"
                    },
                    theirs,
                ),
            ];
            return column()
                .flex_1()
                .min_w_0()
                .child(toolbar)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .children(sides.into_iter().map(|(id, label, lines)| {
                            column()
                        .w_1_2()
                        .min_w_0()
                        .border_r_1()
                        .border_color(cx.theme().border)
                        .child(
                            row().bg(cx.theme().muted).flex_wrap()
                                .justify_between()
                                .pr_2()
                                .child(section(label, cx))
                                .child(self.git_button(
                                id,
                                if id == "conflict-current" {
                                    "Use this side"
                                } else {
                                    "Use incoming side"
                                },
                                words(&[
                                    "checkout",
                                    if id == "conflict-current" {
                                        "--ours"
                                    } else {
                                        "--theirs"
                                    },
                                    "--",
                                    &file.path,
                                ]),
                                Some(
                                    "Replace the working copy of this file with the selected side?",
                                ),
                                cx,
                            )),
                        )
                        .child(
                            scroller(id)
                                .font_family(cx.theme().mono_font_family.clone())
                                .children(lines.lines().take(1200).enumerate().map(
                                    |(index, line)| {
                                        diff_row(
                                            format!(" {line}"),
                                            &[Some(index as u32 + 1)], cx,
                                        )
                                    },
                                )),
                        )
                        })),
                )
                .child(
                    column()
                        .h(relative(0.32))
                        .min_h(px(95.))
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(section("Resolution · working tree diff", cx))
                        .child(self.patch_view("resolution", false, false, cx)),
                );
        }
        let labels = if staged {
            ["Last commit", "Staged version"]
        } else {
            ["Staged version", "Working copy"]
        };
        let header = row()
            .h(px(29.))
            .flex_shrink_0()
            .bg(cx.theme().secondary)
            .children(labels.into_iter().map(|label| {
                div()
                    .w_1_2()
                    .px_3()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child(readable(format!("diff-side-{label}"), label))
            }));
        column()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(toolbar)
            .children(options)
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .when(split, |panel| panel.child(header))
                    .child(self.patch_view(
                        "change-patch",
                        split,
                        !staged && file.index != '?' && !file.has_conflict() && !self.whitespace,
                        cx,
                    )),
            )
    }

    fn patch_view(
        &self,
        key: &'static str,
        split: bool,
        stage: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let index = &self.details.patch;
        let mut pane = column()
            .id(key)
            .flex_1()
            .min_h_0()
            .font_family(cx.theme().mono_font_family.clone());
        if index.binary {
            return pane
                .font_family(cx.theme().font_family.clone())
                .p_5()
                .gap_1()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(readable("binary-file", "Binary file")),
                )
                .child(caption(
                    "Git can track this file, but it has no line-by-line preview.",
                    cx,
                ));
        }
        if let Some(state) = &index.lists {
            let render = cx.processor(move |app, ix: usize, _, cx| {
                app.patch_row(ix, split, stage, cx)
                    .w_full()
                    .into_any_element()
            });
            let mode = usize::from(split);
            let font_id = cx
                .text_system()
                .resolve_font(&font(cx.theme().mono_font_family.clone()));
            let advance = cx
                .text_system()
                .advance(font_id, px(15.), '0')
                .map(|s| s.width)
                .unwrap_or(px(9.));
            let single_gutter = key == "change-patch"
                && self.current_file.as_ref().is_some_and(|(f, staged)| {
                    matches!(if *staged { f.index } else { f.work_tree }, 'A' | 'D' | '?')
                });
            let gutters = if split || single_gutter { 1. } else { 2. };
            let side_width = advance * index.longest_columns as f32
                + px(32. + 51. * gutters + if stage { 23. } else { 0. });
            let width = if split { px(0.) } else { side_width };
            let x = &index.horizontal[mode];
            pane = pane.child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .id("diff-horizontal")
                            .flex()
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(x)
                            .child(
                                div()
                                    .flex_none()
                                    .w(width)
                                    .min_w_full()
                                    .h_full()
                                    .pr_3()
                                    .pb_3()
                                    .child(list(state[mode].clone(), render).size_full()),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&state[mode]).id("diff-vertical-bar"))
                            .child(Scrollbar::horizontal(x).id("diff-horizontal-bar")),
                    ),
            );
        } else if !index.truncated {
            pane = pane.child(section(
                if self.busy {
                    "Loading…"
                } else {
                    "No diff to display."
                },
                cx,
            ));
        }
        if index.truncated {
            pane = pane.child(caption(
                if key == "change-patch" && stage {
                    "Preview limited. Stage the whole file to include the remaining changes."
                } else {
                    "Preview limited to 2,500 lines or 1 MiB."
                },
                cx,
            ));
        }
        pane
    }

    fn patch_row(&self, ix: usize, split: bool, stage: bool, cx: &mut Context<Self>) -> Div {
        let index = &self.details.patch;
        let text = &self.details.text;
        let (left, right) = if split {
            index.pairs[ix]
        } else {
            (Some(ix + index.first_visible), None)
        };
        let first = left.or(right).unwrap();
        let source = self.details.text.clone();
        let line = &index.lines[first];
        let line_text = |i: usize| {
            text[index.lines[i].bytes.clone()]
                .trim_end_matches('\n')
                .trim_end_matches('\r')
        };
        let Some(h) = line.hunk else {
            return diff_row(line_text(first).to_owned(), &[], cx);
        };
        let hunk = &index.hunks[h];
        let can_stage =
            stage && index.single_file && !(index.truncated && h + 1 == index.hunks.len());
        if first == hunk.start {
            return row()
                .bg(cx.theme().muted)
                .px_3()
                .py_1()
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_sm()
                        .child(line_text(first).to_owned()),
                )
                .when(can_stage, |r| {
                    r.child(self.action(
                        format!("hunk-{h}"),
                        "Stage hunk",
                        false,
                        false,
                        cx,
                        move |app, w, cx| app.stage_selection(&source, h, None, w, cx),
                    ))
                });
        }
        let cell = |i: usize, other: Option<usize>, gutters: &[Option<u32>]| {
            let line = line_text(i);
            let content = diff_row_pair(
                line.to_owned(),
                gutters,
                other.filter(|other| *other != i).map(line_text),
                cx,
            );
            if !can_stage {
                return content;
            }
            if !line.starts_with(['+', '-']) {
                return row()
                    .gap_0()
                    .child(div().w(px(23.)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().child(content));
            }
            let offset = i - hunk.start - 1;
            let source = source.clone();
            row()
                .gap_0()
                .bg(diff_colors(line.chars().next().unwrap(), cx).0)
                .child(
                    Button::new(format!("line-{}-{h}-{offset}", self.details.title))
                        .ghost()
                        .p_0()
                        .size(px(23.))
                        .disabled(self.busy)
                        .tooltip(format!(
                            "Stage line {}",
                            index.lines[i]
                                .new
                                .or(index.lines[i].old)
                                .unwrap_or_default()
                        ))
                        .child(
                            div()
                                .size(px(14.))
                                .border_1()
                                .border_color(cx.theme().muted_foreground)
                                .rounded(px(3.)),
                        )
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.stage_selection(&source, h, Some(offset), w, cx)
                        })),
                )
                .child(div().flex_1().min_w_0().child(content))
        };
        if !split {
            if let Some((file, staged)) = &self.current_file {
                match if *staged { file.index } else { file.work_tree } {
                    'D' => return cell(first, None, &[line.old]),
                    'A' | '?' => return cell(first, None, &[line.new]),
                    _ => {}
                }
            }
            return cell(first, None, &[line.old, line.new]);
        }
        let mut r = div().flex();
        for (side, (source, other)) in [(left, right), (right, left)].into_iter().enumerate() {
            let mut half = div().w_1_2().min_w_0().when(side == 0, |d| {
                d.border_r_1().border_color(cx.theme().border)
            });
            if let Some(i) = source {
                half = half.child(cell(
                    i,
                    other,
                    &[if side == 0 {
                        index.lines[i].old
                    } else {
                        index.lines[i].new
                    }],
                ));
            }
            r = r.child(half);
        }
        r
    }

    fn stage_selection(
        &mut self,
        source: &std::rc::Rc<str>,
        h: usize,
        offset: Option<usize>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some((file, false)) = &self.current_file else {
            return;
        };
        if !std::rc::Rc::ptr_eq(source, &self.details.text)
            || self.busy
            || file.path != self.details.title
            || self.whitespace
        {
            return;
        }
        let Some(patch) = self
            .details
            .patch
            .stage_patch(&self.details.text, h, offset)
        else {
            self.report(
                "This selection needs more patch context. Stage the file instead.",
                true,
                cx,
            );
            return;
        };
        self.mutate("Staging changes…", w, cx, move |root| {
            git::stage_patch(root, &patch)
        });
    }

    fn history(&self, repo: &git::Snapshot, compact: bool, cx: &mut Context<Self>) -> Div {
        let query = self.filter.read(cx).value().to_lowercase();
        let mut list = column()
            .id("history-list")
            .size_full()
            .items_start()
            .px_2()
            .pr_4()
            .pb_4()
            .overflow_scroll()
            .track_scroll(&self.commit_scroll);
        let mut matches = 0;
        for (ix, commit) in repo.commits.iter().enumerate().filter(|(_, c)| {
            [&c.subject, &c.author, &c.short]
                .iter()
                .any(|value| value.to_lowercase().contains(&query))
        }) {
            matches += 1;
            let entry = commit.clone();
            let active = self.history_id.as_ref() == Some(&commit.id);
            list = list.child(
                Button::new(format!("commit-{ix}"))
                    .tooltip(commit.subject.clone())
                    .named(commit.subject.clone())
                    .selection(active)
                    .custom(list_style(active, cx))
                    .disabled(self.busy)
                    .justify_start()
                    .min_w_full()
                    .h(px(58.))
                    .px_3()
                    .child(
                        column()
                            .min_w_0()
                            .min_w_full()
                            .gap_1()
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(commit.subject.clone()),
                            )
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{}  ·  {}", commit.author, commit.date)),
                            ),
                    )
                    .on_click(cx.listener(move |app, _, w, cx| app.select_commit(&entry, w, cx))),
            );
        }
        if matches == 0 {
            list = list.child(section(
                if repo.commits.is_empty() {
                    "No commits yet"
                } else {
                    "No matching commits"
                },
                cx,
            ));
        }
        let sidebar = column()
            .w(px(if compact { 260. } else { 305. }))
            .flex_shrink_0()
            .bg(cx.theme().muted)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                column()
                    .p_4()
                    .gap_3()
                    .child(heading("Commit history"))
                    .child(
                        Input::new(&self.filter, "Filter commits")
                            .prefix(icons::search(cx.theme().muted_foreground)),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(list)
                    .scrollbar(
                        &self.commit_scroll,
                        gpui_component::scroll::ScrollbarAxis::Both,
                    ),
            )
            .child(
                self.action(
                    "history-graph",
                    if self.show_graph {
                        "Hide branch graph"
                    } else {
                        "Show branch graph"
                    },
                    false,
                    repo.commits.is_empty(),
                    cx,
                    |app, _, cx| {
                        app.show_graph = !app.show_graph;
                        cx.notify();
                    },
                )
                .ghost()
                .m_2(),
            );
        let render_files = cx.processor(|app, range: std::ops::Range<usize>, _, cx| {
            range
                .filter_map(|ix| {
                    let path = app.details.commit_files.get(ix)?;
                    let target = path.clone();
                    Some(
                        app.action(
                            format!("history-file-{ix}"),
                            path.clone(),
                            false,
                            false,
                            cx,
                            move |app, w, cx| app.select_commit_file(target.clone(), w, cx),
                        )
                        .custom(list_style(
                            app.details.commit_file.as_ref() == Some(path),
                            cx,
                        ))
                        .justify_start()
                        .w_full(),
                    )
                })
                .collect()
        });
        let changed_paths = div()
            .relative()
            .h(px((self.details.commit_files.len().min(3) as f32) * 36.))
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                uniform_list(
                    "history-files",
                    self.details.commit_files.len(),
                    render_files,
                )
                .track_scroll(self.history_scroll.clone())
                .size_full(),
            )
            .vertical_scrollbar(&self.history_scroll);
        let mut actions = row().gap_2();
        if let Some(sha) = &self.history_id {
            let sha = sha.clone();
            let view = cx.weak_entity();
            let can_undo = repo.commits.first().is_some_and(|c| c.id == sha)
                && (repo.upstream.is_empty() || repo.ahead > 0);
            actions = actions.child(gpui_component::button::Button::new("commit-actions").outline().label("Commit actions…").disabled(self.busy)
                .dropdown_menu(move |menu,_,_| {
                    let copy = sha.clone();
                    let tag = sha.clone();
                    let target = view.clone();
                    let mut menu = menu
                        .item(PopupMenuItem::new("Copy commit SHA").on_click(move |_,_,cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))))
                        .item(PopupMenuItem::new("Create tag").on_click(move |_,w,cx| {let _ = target.update(cx, |app,cx| app.open_form(Form::NewTag(tag.clone()),w,cx));}));
                    for (label,args,prompt) in [
                        ("Checkout commit", words(&["switch","--detach",&sha]),"Check out this commit in detached HEAD?"),
                        ("Cherry-pick", words(&["cherry-pick",&sha]),"Apply this commit to the current branch?"),
                        ("Revert commit", words(&["revert","--no-edit",&sha]),"Create a new commit that reverts this commit?"),
                        ("Reset to commit", words(&["reset","--mixed",&sha]),"Move the current branch to this commit and keep files in the working tree?"),
                        ("Undo last commit", words(&["reset","--soft","HEAD^"]),"Undo the last commit and keep its changes staged?"),
                    ] {
                        if label == "Undo last commit" && !can_undo { continue; }
                        let target = view.clone();
                        menu = menu.item(PopupMenuItem::new(label).on_click(move |_,w,cx| {
                            let _ = target.update(cx,|app,cx| app.confirm(prompt,args.clone(),w,cx));
                        }));
                    }
                    menu
                }));
        }

        let mut detail = column().flex_1().min_w_0().min_h_0().overflow_hidden();
        if self.show_graph {
            detail = detail.child(crate::branch_path::strip(
                &repo.commits,
                &repo.branch,
                compact,
                cx,
            ));
            if !repo.tags.is_empty() {
                detail = detail.child(caption(
                    format!(
                        "Tags · {}",
                        repo.tags
                            .iter()
                            .take(5)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    cx,
                ));
            }
        }
        if let Some(commit) = repo
            .commits
            .iter()
            .find(|c| self.history_id.as_ref() == Some(&c.id))
        {
            detail = detail
                .child(
                    column()
                        .id("commit-description")
                        .max_h(relative(0.32))
                        .overflow_y_scrollbar()
                        .h_auto()
                        .p_4()
                        .gap_2()
                        .child(heading(commit.subject.clone()))
                        .child(
                            row()
                                .flex_wrap()
                                .child(caption(
                                    format!(
                                        "{}  ·  {}  ·  {}",
                                        commit.author, commit.date, commit.short
                                    ),
                                    cx,
                                ))
                                .child(div().flex_1())
                                .child(actions),
                        )
                        .when(!self.details.commit_body.is_empty(), |p| {
                            p.child(div().text_sm().child(self.details.commit_body.clone()))
                        }),
                )
                .when_some(self.details.commit_file.as_ref(), |p, path| {
                    let count = self.details.commit_files.len();
                    p.child(
                        row()
                            .px_4()
                            .py_1()
                            .bg(cx.theme().muted)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(readable("history-selected-file", path.clone())),
                            )
                            .when(count > 1, |r| {
                                r.child(
                                    self.action(
                                        "choose-commit-file",
                                        if self.show_history_files {
                                            "Hide files".to_owned()
                                        } else {
                                            format!("Browse {} files", grouped_count(count))
                                        },
                                        false,
                                        false,
                                        cx,
                                        |app, _, cx| {
                                            app.show_history_files = !app.show_history_files;
                                            cx.notify();
                                        },
                                    )
                                    .ghost()
                                    .small(),
                                )
                            }),
                    )
                    .when(count > 1 && self.show_history_files, |pane| {
                        pane.child(changed_paths)
                    })
                })
                .child(self.patch_view("commit-patch", false, false, cx));
        } else {
            detail = detail.child(empty(
                "No commit selected",
                if repo.commits.is_empty() {
                    "Commit your first change to start this history."
                } else {
                    "Choose a commit to review its files."
                },
                cx,
            ));
        }
        div()
            .flex()
            .size_full()
            .min_h_0()
            .child(sidebar)
            .child(detail)
    }

    fn branches(&self, repo: &git::Snapshot, compact: bool, cx: &mut Context<Self>) -> Div {
        let query = self.filter.read(cx).value().to_lowercase();
        let mut list = scroller("ref-list").pr_3();
        let mut matched = false;
        for (remote, names) in [(false, &repo.local), (true, &repo.remote)] {
            let mut names = names
                .iter()
                .enumerate()
                .filter(|(_, name)| name.to_lowercase().contains(&query))
                .peekable();
            if names.peek().is_none() {
                continue;
            }
            matched = true;
            list = list.child(section(
                if remote {
                    "Remote branches"
                } else {
                    "Local branches"
                },
                cx,
            ));
            for (index, name) in names {
                let branch = name.clone();
                let button = self
                    .action(
                        format!("branch-{remote}-{index}"),
                        name.clone(),
                        false,
                        false,
                        cx,
                        move |app, _, cx| {
                            app.stash_selection = None;
                            app.branch_selection = Some((branch.clone(), remote));
                            app.details = Details::default();
                            cx.notify();
                        },
                    )
                    .ghost()
                    .justify_start()
                    .w_full();
                let active = self.branch_selection.as_ref().map_or(
                    !remote && name == &repo.branch && self.stash_selection.is_none(),
                    |(n, r)| n == name && *r == remote,
                );
                list = list.child(
                    row()
                        .mx_2()
                        .px_2()
                        .rounded(px(4.))
                        .gap_1()
                        .when(active, |r| r.bg(cx.theme().accent))
                        .child(icons::navigation(
                            Page::Branches,
                            cx.theme().muted_foreground,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(button.custom(list_style(active, cx))),
                        )
                        .when(!remote && name == &repo.branch, |r| {
                            r.child(caption("Current", cx))
                        }),
                );
            }
        }
        if !matched {
            list = list.child(section(
                if query.is_empty() {
                    "No branches yet"
                } else {
                    "No matching branches"
                },
                cx,
            ));
        }
        if self.show_branch_tools {
            list = list.child(section(format!("Worktrees ({})", repo.worktrees.len()), cx));
            for (index, path) in repo.worktrees.iter().enumerate() {
                let folder = PathBuf::from(path);
                let name = folder
                    .file_name()
                    .unwrap_or(folder.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                list = list.child(
                    self.action(
                        format!("worktree-{index}"),
                        name,
                        false,
                        false,
                        cx,
                        move |app, w, cx| app.open(folder.clone(), w, cx),
                    )
                    .ghost(),
                );
            }
            list = list.child(section(format!("Stashes ({})", repo.stashes.len()), cx));
            for (index, (reference, title)) in repo.stashes.iter().enumerate() {
                let stash = reference.clone();
                let subject = title.clone();
                list = list.child(
                    self.action(
                        format!("stash-{index}"),
                        title.clone(),
                        false,
                        false,
                        cx,
                        move |app, w, cx| {
                            let reference = stash.clone();
                            app.stash_selection = Some(reference.clone());
                            app.branch_selection = None;
                            app.inspect(subject.clone(), w, cx, move |root| {
                                git::preview(
                                    root,
                                    &[
                                        "stash",
                                        "show",
                                        "--include-untracked",
                                        "--patch",
                                        &reference,
                                    ],
                                )
                            });
                        },
                    )
                    .ghost()
                    .justify_start(),
                );
            }
        }
        let sidebar = column()
            .w(px(if compact { 260. } else { 305. }))
            .bg(cx.theme().muted)
            .flex_shrink_0()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                column().p_4().gap_3().child(heading("Branches")).child(
                    Input::new(&self.filter, format!("Filter {}", self.page.label()))
                        .h(px(38.))
                        .prefix(icons::search(cx.theme().muted_foreground)),
                ),
            )
            .child(list)
            .child(
                column()
                    .p_3()
                    .gap_1()
                    .child(self.action(
                        "new-branch",
                        "New branch…",
                        true,
                        false,
                        cx,
                        |app, w, cx| app.open_form(Form::NewBranch, w, cx),
                    ))
                    .child(
                        self.action(
                            "branch-tools",
                            if self.show_branch_tools {
                                "Hide worktrees and stashes"
                            } else {
                                "Worktrees and stashes"
                            },
                            false,
                            false,
                            cx,
                            |app, _, cx| {
                                app.show_branch_tools = !app.show_branch_tools;
                                if !app.show_branch_tools && app.stash_selection.take().is_some() {
                                    app.details = Details::default();
                                }
                                cx.notify();
                            },
                        )
                        .ghost(),
                    )
                    .when(self.show_branch_tools, |p| {
                        p.child(self.action(
                            "new-worktree",
                            "New worktree…",
                            false,
                            false,
                            cx,
                            |app, w, cx| app.open_form(Form::NewWorktree, w, cx),
                        ))
                    }),
            );
        let mut detail = column().flex_1().min_w_0();
        if let Some(reference) = &self.stash_selection {
            detail = detail.child(
                row()
                    .p_3()
                    .child(heading(
                        repo.stashes
                            .iter()
                            .find(|(key, _)| key == reference)
                            .map(|(_, subject)| subject)
                            .unwrap_or(reference)
                            .clone(),
                    ))
                    .child(div().flex_1())
                    .child(self.git_button(
                        "restore-stash",
                        "Restore changes",
                        words(&["stash", "apply", reference]),
                        Some("Apply this stash to the working tree? The stash will be kept."),
                        cx,
                    ))
                    .child(self.git_button(
                        "drop-stash",
                        "Discard stash",
                        words(&["stash", "drop", reference]),
                        Some("Permanently discard this stash?"),
                        cx,
                    )),
            );
        } else {
            let (name, remote) = self
                .branch_selection
                .clone()
                .unwrap_or((repo.branch.clone(), false));
            let current = !remote && name == repo.branch;
            let mut controls = row().flex_wrap().px_5().pb_3();
            if !current {
                let branch = name.clone();
                let switch = if remote {
                    words(&["switch", "--track", "--", &name])
                } else {
                    words(&["switch", "--", &name])
                };
                controls = controls
                    .child(
                        self.git_button("switch", "Switch to this branch", switch, None, cx)
                            .primary(),
                    )
                    .child(self.action(
                        "compare",
                        "Compare branches",
                        false,
                        false,
                        cx,
                        move |app, w, cx| {
                            let branch = branch.clone();
                            app.inspect(format!("Compare {branch}"), w, cx, move |root| {
                                let range = format!("HEAD...{branch}");
                                git::preview(
                                    root,
                                    &["log", "--left-right", "--oneline", &range, "--"],
                                )
                            });
                        },
                    ))
                    .child(self.git_button(
                        "merge",
                        "Merge into current",
                        words(&["merge", "--no-edit", "--", &name]),
                        Some("Merge the selected branch into the current branch?"),
                        cx,
                    ))
                    .child(self.git_button(
                        "rebase",
                        "Rebase current onto this",
                        words(&["rebase", "--", &name]),
                        Some("Rebase the current branch onto the selected branch?"),
                        cx,
                    ));
            }
            if !remote && repo.local.contains(&name) {
                let selected = name.clone();
                controls = controls.child(self.action(
                    "rename",
                    "Rename",
                    false,
                    false,
                    cx,
                    move |app, w, cx| app.open_form(Form::RenameBranch(selected.clone()), w, cx),
                ));
                if name != repo.branch {
                    controls = controls.child(self.git_button(
                        "delete-branch",
                        "Delete merged branch",
                        words(&["branch", "-d", "--", &name]),
                        Some("Delete this local branch if it is fully merged?"),
                        cx,
                    ));
                }
            }
            detail = detail
                .child(
                    column()
                        .p_5()
                        .gap_2()
                        .child(heading(name.clone()))
                        .child(caption(
                            if !current {
                                if remote {
                                    format!(
                                        "Remote branch · Compare with {} before switching.",
                                        repo.branch
                                    )
                                } else {
                                    format!("Local branch · You are working on {}.", repo.branch)
                                }
                            } else if repo.upstream.is_empty() {
                                "Current branch · No upstream configured".into()
                            } else if repo.ahead == 0 && repo.behind == 0 {
                                format!("Current branch · Up to date with {}", repo.upstream)
                            } else {
                                let mut counts = Vec::new();
                                if repo.ahead > 0 {
                                    counts.push(format!("{} ahead", repo.ahead));
                                }
                                if repo.behind > 0 {
                                    counts.push(format!("{} behind", repo.behind));
                                }
                                format!(
                                    "Current branch · {} · {}",
                                    repo.upstream,
                                    counts.join(", ")
                                )
                            },
                            cx,
                        )),
                )
                .child(controls);
        }
        if self.stash_selection.is_some() || !self.details.title.is_empty() {
            detail = detail
                .child(section(
                    if self.stash_selection.is_some() {
                        "Stashed changes"
                    } else {
                        "Commit comparison"
                    },
                    cx,
                ))
                .child(self.patch_view("branch-patch", false, false, cx));
        } else if self
            .branch_selection
            .as_ref()
            .is_none_or(|(name, _)| *name == repo.branch)
        {
            if let Some(commit) = repo.commits.first() {
                detail = detail.child(
                    column()
                        .mx_5()
                        .mt_3()
                        .pt_4()
                        .gap_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Latest commit"),
                        )
                        .child(div().child(commit.subject.clone()))
                        .child(caption(
                            format!("{}  ·  {}", commit.author, commit.date),
                            cx,
                        ))
                        .child(row().child(self.action(
                            "branch-history",
                            "View commit history",
                            false,
                            false,
                            cx,
                            |app, w, cx| app.navigate(Page::History, w, cx),
                        ))),
                );
            }
        }
        div().flex().flex_1().min_h_0().child(sidebar).child(detail)
    }

    fn pulls(&self, repo: &git::Snapshot, compact: bool, cx: &mut Context<Self>) -> Div {
        let create = self.action(
            "new-pr",
            "New pull request…",
            true,
            false,
            cx,
            |app, w, cx| {
                app.external("Opening GitHub…", w, cx, |root| {
                    git::run("gh", root, &["pr", "create", "--web"])
                });
            },
        );
        let issue = self
            .action(
                "new-issue",
                "New issue…",
                false,
                false,
                cx,
                |app, w, cx| {
                    app.external("Opening GitHub…", w, cx, |root| {
                        git::run("gh", root, &["issue", "create", "--web"])
                    });
                },
            )
            .ghost();
        let reload = self.action(
            "load-pr",
            "Refresh pull requests",
            false,
            self.pull_task.is_some(),
            cx,
            |app, w, cx| app.load_pulls(w, cx),
        );
        let state = self.pull_requests.as_ref();
        let requests = state.and_then(|result| result.as_ref().ok());
        if requests.is_none_or(Vec::is_empty) {
            let has_remote = repo.origin.is_some() || !repo.remote.is_empty();
            let mut content = column()
                .w_full()
                .max_w(px(690.))
                .p_6()
                .gap_3()
                .child(heading("Pull requests"));
            if !has_remote {
                content = content
                    .child(caption(
                        "Connect this repository to GitHub to review pull requests.",
                        cx,
                    ))
                    .child(div().child(self.action(
                        "pr-remote",
                        "Set remote URL…",
                        true,
                        false,
                        cx,
                        |app, w, cx| app.open_form(Form::Remote, w, cx),
                    )));
            } else if self.pull_task.is_some() {
                content = content.child(caption("Looking for open pull requests…", cx));
            } else if let Some(Err(reason)) = state {
                content = content
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Couldn’t load pull requests"),
                    )
                    .child(caption(reason.clone(), cx))
                    .child(
                        row().child(reload).child(
                            self.action(
                                "pr-account",
                                "Account settings",
                                false,
                                false,
                                cx,
                                |app, w, cx| {
                                    app.settings_tab = SettingsTab::Accounts;
                                    app.navigate(Page::Settings, w, cx);
                                },
                            )
                            .ghost(),
                        ),
                    );
            } else if requests.is_some() {
                content = content
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No open pull requests"),
                    )
                    .child(caption(
                        "Open one to ask someone to review changes from a branch.",
                        cx,
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .child(create)
                            .child(issue)
                            .child(reload.ghost()),
                    );
            } else {
                content = content
                    .child(caption(
                        "Load open pull requests to review a branch and its checks.",
                        cx,
                    ))
                    .child(div().child(reload));
            }
            return column().size_full().items_center().pt_6().child(content);
        }
        let requests = requests.expect("nonempty pull request list");
        let query = self.filter.read(cx).value().to_lowercase();
        let mut list = scroller("pr-list").pr_3();
        let mut visible = 0;
        for pr in requests.iter().filter(|pr| {
            [&pr.number, &pr.title, &pr.head, &pr.base]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
        }) {
            visible += 1;
            let selection = pr.clone();
            let selected = self
                .pr_selection
                .as_ref()
                .is_some_and(|p| p.number == pr.number);
            list = list.child(
                Button::new(format!("pr-{}", pr.number))
                    .named(format!("#{} {}", pr.number, pr.title))
                    .ghost()
                    .w_full()
                    .h_auto()
                    .py_2()
                    .px_2()
                    .disabled(self.busy)
                    .justify_start()
                    .when(selected, |b| b.bg(cx.theme().accent))
                    .child(
                        row()
                            .items_start()
                            .child(icons::navigation(Page::PullRequests, cx.theme().foreground))
                            .child(
                                column()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .truncate()
                                            .child(format!("#{}  {}", pr.number, pr.title)),
                                    )
                                    .child(caption(format!("{} → {}", pr.head, pr.base), cx)),
                            ),
                    )
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.pr_selection = Some(selection.clone());
                        app.details = Details::default();
                        app.inspect_pr_checks(selection.number.clone(), window, cx);
                        cx.notify();
                    })),
            );
        }
        if visible == 0 {
            list = list.child(section("No matching pull requests", cx));
        }
        let mut detail = column().flex_1().min_w_0();
        if let Some(pr) = &self.pr_selection {
            let checkout = pr.number.clone();
            let browser = pr.number.clone();
            let inspect = pr.number.clone();
            let mut checks = column().min_w_0();
            if self.details.title == "Checks" {
                if self.details.text.trim().is_empty() {
                    checks = checks.child(caption("No checks reported for this pull request.", cx));
                }
                for (ix, line) in self.details.text.lines().enumerate() {
                    let fields: Vec<_> = line.split('\t').collect();
                    if fields.len() < 4 {
                        continue;
                    }
                    let state = fields[1];
                    let tone = match fields[2] {
                        "pass" => cx.theme().success,
                        "fail" | "cancel" => cx.theme().danger,
                        _ => cx.theme().muted_foreground,
                    };
                    let mut item = row()
                        .min_h(px(42.))
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(fields[0].to_owned()),
                        )
                        .child(
                            div()
                                .rounded(px(5.))
                                .px_2()
                                .py_1()
                                .bg(tone.opacity(0.10))
                                .text_color(tone)
                                .child(
                                    match state {
                                        "SUCCESS" => "Passed",
                                        "FAILURE" => "Failed",
                                        "IN_PROGRESS" => "In progress",
                                        "QUEUED" => "Queued",
                                        other => other,
                                    }
                                    .to_owned(),
                                ),
                        );
                    if fields[2] == "fail"
                        && let Some(run) = fields[3]
                            .split_once("/actions/runs/")
                            .and_then(|(_, tail)| tail.split('/').next())
                            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                    {
                        let run = run.to_owned();
                        item = item.child(self.action(
                            format!("rerun-{ix}"),
                            "Re-run failed jobs",
                            false,
                            false,
                            cx,
                            move |app, w, cx| {
                                let run = run.clone();
                                app.external("Requesting workflow re-run…", w, cx, move |root| {
                                    git::run("gh", root, &["run", "rerun", &run, "--failed"]).map(
                                        |_| {
                                            "Re-run requested. Refresh checks to see progress."
                                                .into()
                                        },
                                    )
                                });
                            },
                        ));
                    }
                    checks = checks.child(item);
                }
            }
            detail = detail.child(
                scroller("pr-detail")
                    .p_4()
                    .gap_4()
                    .child(heading(format!("#{}  {}", pr.number, pr.title)))
                    .child(
                        row()
                            .flex_wrap()
                            .child(
                                div()
                                    .rounded(px(6.))
                                    .px_2()
                                    .py_1()
                                    .bg(cx.theme().accent)
                                    .child("Open"),
                            )
                            .child(caption(format!("Merge {} into {}", pr.head, pr.base), cx)),
                    )
                    .child(
                        row()
                            .flex_wrap()
                            .child(self.action(
                                "pr-checkout",
                                "Checkout branch",
                                true,
                                false,
                                cx,
                                move |app, w, cx| {
                                    let number = checkout.clone();
                                    app.mutate("Checking out pull request…", w, cx, move |root| {
                                        git::run("gh", root, &["pr", "checkout", &number])
                                    });
                                },
                            ))
                            .child(self.action(
                                "pr-browser",
                                "Open on GitHub",
                                false,
                                false,
                                cx,
                                move |app, w, cx| {
                                    let number = browser.clone();
                                    app.external("Opening pull request…", w, cx, move |root| {
                                        git::run("gh", root, &["pr", "view", "--web", &number])
                                    });
                                },
                            )),
                    )
                    .child(
                        row()
                            .pt_3()
                            .border_t_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(19.))
                                    .child("Checks"),
                            )
                            .child(self.action(
                                "pr-checks",
                                "Refresh checks",
                                false,
                                false,
                                cx,
                                move |app, w, cx| app.inspect_pr_checks(inspect.clone(), w, cx),
                            )),
                    )
                    .child(checks),
            );
        } else {
            detail = detail.child(empty(
                "Pull request details",
                "Select a pull request to check out its branch or review checks.",
                cx,
            ));
        }
        let sidebar = column()
            .w(px(if compact { 260. } else { 305. }))
            .flex_shrink_0()
            .bg(cx.theme().muted)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                column()
                    .p_4()
                    .gap_3()
                    .child(heading("Pull requests"))
                    .child(
                        Input::new(&self.filter, "Filter pull requests")
                            .prefix(icons::search(cx.theme().muted_foreground)),
                    ),
            )
            .child(list)
            .child(
                column()
                    .p_3()
                    .gap_1()
                    .child(create)
                    .child(row().flex_wrap().child(issue).child(reload.ghost().small())),
            );
        div().flex().flex_1().min_h_0().child(sidebar).child(detail)
    }

    pub(super) fn inspect_pr_checks(
        &mut self,
        number: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.inspect("Checks".into(),window,cx,move |root| {
            // pr view succeeds for failed or pending checks, unlike gh pr checks.
            git::run("gh",root,&["pr","view",&number,"--json","statusCheckRollup","--jq",
                r#".statusCheckRollup[] | (.conclusion // "" | if . == "" then null else . end) as $end | ($end // .state // .status // "UNKNOWN") as $s | [.name // .context // "Check", $s, (if $s == "SUCCESS" then "pass" elif $s == "FAILURE" or $s == "TIMED_OUT" then "fail" elif $s == "CANCELLED" then "cancel" else "pending" end), (.detailsUrl // .targetUrl // "")] | @tsv"#])
        });
    }

    pub(super) fn load_pulls(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        if self.pull_task.is_some() {
            return;
        }
        let work = cx.background_executor().spawn(async move {
            let requests = git::pull_requests(&root);
            (root, requests)
        });
        self.pull_task = Some(cx.spawn_in(window, async move |view, cx| {
            let (root, result) = work.await;
            let _ = view.update_in(cx, |app, window, cx| {
                if app.root().as_ref() != Some(&root) {
                    return;
                }
                app.pr_selection = result.as_ref().ok().and_then(|items| {
                    app.pr_selection
                        .as_ref()
                        .and_then(|old| items.iter().find(|pr| pr.number == old.number))
                        .or(items.first())
                        .cloned()
                });
                app.pull_requests = Some(result);
                app.pull_task = None;
                if app.page == Page::PullRequests {
                    app.details = Details::default();
                    if !app.busy
                        && let Some(pr) = &app.pr_selection
                    {
                        app.inspect_pr_checks(pr.number.clone(), window, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn external(
        &mut self,
        label: &str,
        window: &Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&Path) -> git::Result<String> + Send + 'static,
    ) {
        let root = self.root().or_else(|| std::env::current_dir().ok());
        if let Some(root) = root {
            self.job(
                label,
                window,
                cx,
                move || run(&root),
                |app, output, _, cx| {
                    app.report(
                        if output.trim().is_empty() {
                            "Done.".into()
                        } else {
                            output
                        },
                        false,
                        cx,
                    );
                },
            );
        }
    }

    fn settings(&self, cx: &mut Context<Self>) -> Div {
        let tabs = [
            (SettingsTab::Accounts, "Accounts", icons::Glyph::Account),
            (SettingsTab::Git, "Git", icons::Glyph::Settings),
            (
                SettingsTab::Integrations,
                "Integrations",
                icons::Glyph::Terminal,
            ),
            (SettingsTab::Appearance, "Appearance", icons::Glyph::Monitor),
        ];
        let rail = column()
            .w(px(178.))
            .flex_shrink_0()
            .p_2()
            .gap_1()
            .bg(cx.theme().muted)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(section("Settings", cx))
            .children(tabs.into_iter().map(|(tab, label, icon)| {
                let selected = self.settings_tab == tab;
                Button::new(format!("settings-{label}"))
                    .named(label)
                    .selection(selected)
                    .ghost()
                    .disabled(self.busy)
                    .w_full()
                    .h(px(44.))
                    .justify_start()
                    .when(selected, |b| b.bg(cx.theme().accent))
                    .child(
                        row()
                            .gap_3()
                            .child(icons::glyph(icon, cx.theme().foreground))
                            .child(label),
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.settings_tab = tab;
                        if tab == SettingsTab::Accounts {
                            app.refresh_accounts(cx);
                        }
                        cx.notify();
                    }))
            }));
        let settings_border = cx.theme().border;
        let settings_group = || {
            column()
                .w_full()
                .max_w(px(720.))
                .gap_3()
                .p_4()
                .border_t_1()
                .border_color(settings_border)
        };
        let panel = match self.settings_tab {
            SettingsTab::Appearance => {
                let choices = [Appearance::Light, Appearance::Dark, Appearance::System].into_iter().map(|theme| {
                    self.action(theme.label(), theme.label(), self.appearance == theme, false, cx,
                        move |app, w, cx| app.set_appearance(theme, w, cx))
                }).collect::<Vec<_>>();
                column().gap_4().child(heading("Appearance")).child(settings_group().child(div().font_weight(FontWeight::SEMIBOLD).child("Color theme"))
                    .child(row().flex_wrap().children(choices)).child(caption("System Default follows your operating system appearance.", cx)))
            }
            SettingsTab::Accounts => {
                let mut github = settings_group().child(row()
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_size(px(20.)).child("GitHub.com"))
                    .child(self.action("auth-refresh","Refresh",false,self.accounts.is_none(),cx,|app,_,cx|app.refresh_accounts(cx))));
                let mut author = settings_group().child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(20.)).child("Git author"));
                if let Some(accounts) = &self.accounts {
                    github = match &accounts.profile {
                        Ok((login,name)) => {
                            let url = format!("https://github.com/{login}");
                            let initial = name.chars().next().or_else(||login.chars().next()).unwrap_or('?').to_uppercase().to_string();
                            let mut identity = column().min_w_0().flex_1();
                            if !name.is_empty() { identity = identity.child(div().font_weight(FontWeight::SEMIBOLD).child(readable("account-name", name.clone()))); }
                            identity = identity.child(div().font_weight(FontWeight::SEMIBOLD).child(readable("account-login",format!("@{login}"))))
                                .child(caption("Signed in through GitHub CLI",cx));
                            github.child(row().gap_3().flex_wrap()
                                .child(div().flex().items_center().justify_center().size(px(42.)).rounded_full().bg(cx.theme().accent).font_weight(FontWeight::BOLD).child(initial))
                                .child(identity)
                                .child(self.action("view-profile","View profile",false,false,cx,move |_,_,cx|cx.open_url(&url))))
                        }
                        Err(reason) => github.child(caption(reason.clone(),cx)),
                    };
                    if !accounts.saved_logins.is_empty() {
                        github = github.child(caption(format!("Saved in Git Credential Manager: {}",accounts.saved_logins.join(", ")),cx));
                    }
                    author = author.child(caption(if self.repo.is_some() {"Commit identity for this repository"} else {"Default commit identity"},cx));
                    for (label,value) in [("Name",&accounts.author_name),("Email",&accounts.author_email)] {
                        author = author.child(row()
                            .child(div().w(px(60.)).child(caption(label,cx)))
                            .child(div().flex_1().min_w_0().child(readable(format!("author-{label}"),if value.is_empty() {"Unconfigured".to_owned()} else {value.clone()}))));
                    }
                } else {
                    github = github.child(caption("Checking your account…",cx));
                }
                column().gap_4().child(heading("Accounts")).child(github)
                    .child(author.child(self.action("account-author","Set author identity",false,self.repo.is_none(),cx,|app,w,cx|app.open_form(Form::Identity,w,cx)).justify_start()))
                    .child(settings_group().child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child("GitHub Enterprise"))
                        .child(caption("Browse repositories on an Enterprise host signed in through GitHub CLI.",cx))
                        .child(self.action("enterprise-repos","Browse repositories",false,false,cx,|app,w,cx| {
                            app.navigate(Page::Repositories,w,cx); app.open_form(Form::Clone,w,cx);app.change_clone_source(CloneSource::Enterprise,w,cx);
                        }).justify_start()))
            }
            SettingsTab::Git => column().gap_4().child(heading("Git")).child(settings_group().child(div().font_weight(FontWeight::SEMIBOLD).child("Repository configuration"))
                .child(caption("Set the author and remote for the current repository.", cx))
                .child(row().child(self.action("identity", "Set author identity", false, self.repo.is_none(), cx, |app, w, cx| app.open_form(Form::Identity, w, cx)))
                    .child(self.action("settings-origin", "Change origin URL", false, self.repo.is_none(), cx, |app, w, cx| app.open_form(Form::Remote, w, cx))))),
            SettingsTab::Integrations => column().gap_4().child(heading("Integrations"))
                .child(settings_group().child(row().child(column().min_w_0().flex_1()
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("External editor"))
                    .child(caption(self.editor.as_ref().and_then(|p|p.file_name()).map(|s|s.to_string_lossy().into_owned()).unwrap_or_else(||"Choose the editor GitDesk opens for this repository.".into()),cx)))
                    .child(self.action("choose-editor","Choose application",false,false,cx,|app,w,cx|app.choose_editor(w,cx))))
                    .child(self.action("open-editor","Open repository in editor",true,self.repo.is_none() || self.editor.is_none(),cx,|app,w,cx|{
                        if let Some(root)=app.root(){app.launch_editor(root,w,cx);}
                    })))
                .child(settings_group().child(row().child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child("Git LFS"))
                    .child(self.action("lfs-version","Check installation",false,self.repo.is_none(),cx,|app,w,cx|app.external("Checking Git LFS…",w,cx,|root|git::git(root,&["lfs","version"]))))))
                .child(settings_group().child(row().child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child("Repository folder"))
                    .child(self.action("folder","Open folder",false,self.repo.is_none(),cx,|app,w,cx|app.external("Opening folder…",w,cx,open_local))))),
        };
        column().h_full().child(
            div()
                .flex()
                .min_h_0()
                .flex_1()
                .child(rail)
                .child(scroller("settings-panel").min_w_0().p_5().child(panel)),
        )
    }
}

impl Render for GitDesk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.page == Page::Changes
            && let Some(repo) = self.repo.as_mut()
            && repo.files.filter(self.filter.read(cx).value().as_ref())
        {
            self.file_scroll
                .scroll_to_item_strict(0, ScrollStrategy::Top);
        }
        let page = match (self.page, self.repo.as_ref()) {
            (Page::Repositories, _) => self.repositories(cx),
            (Page::Settings, _) => self.settings(cx),
            (_, None) => empty(
                "Open a repository",
                "Use Open repository to select a Git working tree.",
                cx,
            ),
            (Page::Changes, Some(repo)) => self.changes(repo, window.viewport_size(), cx),
            (Page::History, Some(repo)) => {
                self.history(repo, window.viewport_size().width < px(990.), cx)
            }
            (Page::Branches, Some(repo)) => {
                self.branches(repo, window.viewport_size().width < px(990.), cx)
            }
            (Page::PullRequests, Some(repo)) => {
                self.pulls(repo, window.viewport_size().width < px(990.), cx)
            }
        };
        let footer = row()
            .px_3()
            .py_1()
            .min_h(px(26.))
            .text_sm()
            .bg(cx.theme().muted)
            .border_t_1()
            .border_color(cx.theme().border)
            .text_color(if self.error {
                cx.theme().danger
            } else {
                cx.theme().muted_foreground
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_h(px(100.))
                    .id("status")
                    .overflow_y_scrollbar()
                    .h_auto()
                    .child(readable("status-message", self.status.clone())),
            )
            .children(
                self.repo
                    .as_ref()
                    .filter(|repo| !repo.upstream.is_empty())
                    .map(|repo| caption(repo.upstream.clone(), cx)),
            );
        let form = (self.page != Page::Repositories)
            .then(|| self.form_view(cx))
            .flatten();
        let mut layout = div()
            .relative()
            .flex()
            .size_full()
            .text_size(px(15.))
            .font_family(cx.theme().font_family.clone())
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.toolbar(window.viewport_size().width < px(990.), cx))
                    .when(self.repo.is_some(), |body| body.child(self.navigation(cx)))
                    .children(form)
                    .child(column().flex_1().min_h_0().overflow_hidden().child(page))
                    .when(
                        self.busy
                            || self.error
                            || !matches!(self.status.as_str(), "Ready" | "Repository opened."),
                        |body| body.child(footer),
                    ),
            );
        if self.show_repo_actions {
            layout = layout
                .on_key_down(cx.listener(|app, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "escape" {
                        app.show_repo_actions = false;
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .child(self.repository_actions(cx));
        }
        if self.page == Page::Repositories
            && let Some(form) = self.form_view(cx)
        {
            let scope = self.dialog_focus.clone();
            let dialog = div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().background.opacity(0.75))
                .p_4()
                .child(
                    column()
                        .id("repo-dialog")
                        .track_focus(&scope)
                        .tab_group()
                        .tab_stop(false)
                        .capture_key_down(cx.listener(move |app, event: &KeyDownEvent, w, cx| {
                            match event.keystroke.key.as_str() {
                                "escape" => {
                                    app.dismiss_form(w, cx);
                                }
                                "tab" => {
                                    let mut first = None;
                                    loop {
                                        if event.keystroke.modifiers.shift {
                                            w.focus_prev();
                                        } else {
                                            w.focus_next();
                                        }
                                        let Some(focus) = w.focused(cx) else {
                                            break;
                                        };
                                        if scope.contains_focused(w, cx)
                                            || first.as_ref() == Some(&focus)
                                        {
                                            break;
                                        }
                                        first.get_or_insert(focus);
                                    }
                                }
                                _ => return,
                            }
                            w.prevent_default();
                            cx.stop_propagation();
                        }))
                        .w_full()
                        .max_w(px(520.))
                        .max_h(relative(1.))
                        .overflow_y_scrollbar()
                        .h_auto()
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded(px(9.))
                        .bg(cx.theme().background)
                        .shadow_md()
                        .child(form),
                );
            #[cfg(windows)]
            let dialog = crate::accessibility::modal(dialog, self.form.as_ref().unwrap().title());
            layout = layout.child(dialog);
        }
        #[cfg(windows)]
        {
            return crate::accessibility::frame(layout);
        }
        #[cfg(not(windows))]
        layout
    }
}

fn words(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).into()).collect()
}

fn open_local(path: &Path) -> git::Result<String> {
    let directory = path.parent().unwrap_or(path);
    let executable = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    git::process(executable, directory)
        .arg(path)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(String::new())
}

#[derive(Default)]
pub(super) struct PatchIndex {
    lines: Vec<PatchLine>,
    hunks: Vec<std::ops::Range<usize>>,
    pairs: Vec<(Option<usize>, Option<usize>)>,
    lists: Option<[ListState; 2]>,
    first_visible: usize,
    longest_columns: usize,
    horizontal: [ScrollHandle; 2],
    single_file: bool,
    binary: bool,
    truncated: bool,
}

struct PatchLine {
    bytes: std::ops::Range<usize>,
    hunk: Option<usize>,
    old: Option<u32>,
    new: Option<u32>,
}

impl PatchIndex {
    pub(super) fn new(preview: &git::Preview) -> Self {
        let mut index = Self {
            truncated: preview.truncated,
            ..Self::default()
        };
        let mut offset = 0;
        let (mut old, mut new) = (0u32, 0u32);
        let mut current = None;
        let mut files = 0;
        for (i, line) in preview.text.split_inclusive('\n').enumerate() {
            if i == git::PREVIEW_LINES {
                index.truncated = true;
                break;
            }
            if line.starts_with("diff --git ") {
                files += 1;
                current = None;
            }
            if line.starts_with("@@ ") && files > 0 {
                current = Some(index.hunks.len());
                index.hunks.push(i..i + 1);
                (old, new) = hunk_numbers(line);
            }
            let a = (current.is_some() && line.starts_with([' ', '-'])).then_some(old);
            let b = (current.is_some() && line.starts_with([' ', '+'])).then_some(new);
            old = old.saturating_add(a.is_some() as u32);
            new = new.saturating_add(b.is_some() as u32);
            if let Some(h) = current {
                index.hunks[h].end = i + 1;
            }
            index.lines.push(PatchLine {
                bytes: offset..offset + line.len(),
                hunk: current,
                old: a,
                new: b,
            });
            offset += line.len();
        }
        index.single_file = files == 1 && preview.text.starts_with("diff --git ");
        index.binary = index.single_file
            && index.hunks.is_empty()
            && preview.text.lines().any(|line| {
                (line.starts_with("Binary files ") && line.ends_with(" differ"))
                    || line == "GIT binary patch"
            });
        if index.single_file
            && let Some(first) = index.hunks.first()
        {
            index.first_visible = first.start;
        }
        index.longest_columns = index.lines[index.first_visible..]
            .iter()
            .map(|line| {
                preview.text[line.bytes.clone()]
                    .trim_end_matches(['\r', '\n'])
                    .chars()
                    .map(|ch| if ch == '\t' { 4 } else { 1 })
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0);
        let mut i = index.first_visible;
        while i < index.lines.len() {
            index.pairs.push((Some(i), Some(i)));
            if let Some(h) = index.lines[i].hunk {
                let start = i + 1;
                let end = index.hunks[h].end;
                let prefixes: Vec<_> = index.lines[start..end]
                    .iter()
                    .map(|l| preview.text.as_bytes()[l.bytes.start])
                    .collect();
                index.pairs.extend(
                    split_rows(&prefixes)
                        .into_iter()
                        .map(|(a, b)| (a.map(|n| n + start), b.map(|n| n + start))),
                );
                i = end;
            } else {
                i += 1;
            }
        }
        if !index.lines.is_empty() {
            index.lists = Some(
                [index.lines.len() - index.first_visible, index.pairs.len()]
                    .map(|n| ListState::new(n, ListAlignment::Top, px(64.))),
            );
        }
        index
    }

    fn stage_patch(&self, text: &str, h: usize, offset: Option<usize>) -> Option<String> {
        let range = self.hunks.get(h)?;
        if !self.single_file || (self.truncated && h + 1 == self.hunks.len()) {
            return None;
        }
        let header = &text[..self.lines[self.hunks[0].start].bytes.start];
        let hunk = &text[self.lines[range.start].bytes.start..self.lines[range.end - 1].bytes.end];
        match offset {
            Some(i) => git::line_patch(header, hunk, i),
            None => Some(format!("{header}{hunk}")),
        }
    }
}

fn hunk_numbers(header: &str) -> (u32, u32) {
    let mut parts = header.split_whitespace().skip(1).take(2).map(|part| {
        part.trim_start_matches(['-', '+'])
            .split(',')
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    });
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

// Each cell retains its source patch index for independent line staging.
fn split_rows(prefixes: &[u8]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::with_capacity(prefixes.len());
    let mut pos = 0;
    while pos < prefixes.len() {
        if !matches!(prefixes[pos], b'+' | b'-') {
            rows.push((Some(pos), Some(pos)));
            pos += 1;
            continue;
        }
        let start = pos;
        while prefixes.get(pos) == Some(&b'-') {
            pos += 1;
        }
        let additions = pos;
        while prefixes.get(pos) == Some(&b'+') {
            pos += 1;
        }
        for i in 0..(additions - start).max(pos - additions) {
            rows.push((
                (i < additions - start).then_some(start + i),
                (i < pos - additions).then_some(additions + i),
            ));
        }
    }
    rows
}

#[cfg(test)]
mod diff_tests {
    use super::{PatchIndex, split_rows};
    use crate::git::Preview;

    #[test]
    fn only_complete_hunks_can_stage_from_a_limited_preview() {
        let header = "diff --git a/x b/x\n--- a/x\n+++ b/x\n";
        let first = "@@ -1,2 +1,3 @@\n a\n+added\n b\n";
        let partial = "@@ -20,1 +21,4 @@\n x\n+one\n";
        let preview = Preview {
            text: format!("{header}{first}{partial}"),
            truncated: true,
        };
        let index = PatchIndex::new(&preview);
        assert_eq!(
            index.stage_patch(&preview.text, 0, None),
            Some(format!("{header}{first}"))
        );
        assert!(index.stage_patch(&preview.text, 0, Some(1)).is_some());
        assert!(index.stage_patch(&preview.text, 1, None).is_none());
        assert!(index.stage_patch(&preview.text, 1, Some(1)).is_none());
    }

    #[test]
    fn replacements_preserve_patch_indices_in_each_column() {
        assert_eq!(
            split_rows(b" --+ ++-"),
            vec![
                (Some(0), Some(0)),
                (Some(1), Some(3)),
                (Some(2), None),
                (Some(4), Some(4)),
                (None, Some(5)),
                (None, Some(6)),
                (Some(7), None)
            ]
        );
    }
}

fn diff_row(line: String, gutters: &[Option<u32>], cx: &App) -> Div {
    diff_row_pair(line, gutters, None, cx)
}

fn diff_row_pair(line: String, gutters: &[Option<u32>], paired: Option<&str>, cx: &App) -> Div {
    let line = line.replace('\t', "    ");
    let mut highlight = None;
    if let Some(other) = paired {
        let other = other.replace('\t', "    ");
        let value = &line[1..];
        let other = &other[1..];
        let start: usize = value
            .chars()
            .zip(other.chars())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let tail: usize = value[start..]
            .chars()
            .rev()
            .zip(other[start..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        if start < value.len() - tail {
            highlight = Some(1 + start..line.len() - tail);
        }
    }
    let prefix = line.chars().next().unwrap_or(' ');
    let (bg, fg) = diff_colors(prefix, cx);
    let number = |value: Option<u32>| {
        div()
            .w(px(43.))
            .flex_shrink_0()
            .text_right()
            .text_color(cx.theme().muted_foreground)
            .child(value.map(|value| value.to_string()).unwrap_or_default())
    };
    let line: SharedString = line.into();
    let content =
        StyledText::new(line.clone()).with_highlights(highlight.into_iter().map(|range| {
            let tint = if prefix == '+' {
                cx.theme().success
            } else {
                cx.theme().danger
            };
            (
                range,
                HighlightStyle {
                    background_color: Some(tint.opacity(0.24)),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
            )
        }));
    #[cfg(windows)]
    let content =
        crate::accessibility::label(content, format!("diff-line-{gutters:?}").into(), line);
    row()
        .gap_2()
        .px_2()
        .min_h(px(27.))
        .text_size(px(15.))
        .line_height(px(24.))
        .bg(bg)
        .text_color(fg)
        .children(gutters.iter().copied().map(number))
        .child(div().min_w_0().flex_1().child(content))
}
