#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
mod accessibility;
mod branch_path;
mod controls;
mod git;
mod icons;
mod views;

use gpui::{prelude::*, *};
use gpui_component::{Root, Theme, ThemeMode, input::InputState};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}

impl Appearance {
    fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::System => "System Default",
        }
    }

    fn stored(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    fn from_value(value: &str) -> Self {
        match value.trim() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    fn apply(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::Light => Theme::change(ThemeMode::Light, Some(window), cx),
            Self::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
            Self::System => Theme::sync_system_appearance(Some(window), cx),
        }
        let theme = Theme::global_mut(cx);
        let dark = theme.is_dark();
        theme.font_family = "Instrument Sans".into();
        if cfg!(windows) {
            theme.mono_font_family = "Consolas".into();
        }
        theme.font_size = px(16.);
        theme.radius = px(6.);
        theme.background = rgb(if dark { 0x161f25 } else { 0xffffff }).into();
        theme.foreground = rgb(if dark { 0xe5edf0 } else { 0x18232d }).into();
        theme.muted = rgb(if dark { 0x202c33 } else { 0xf2f4f6 }).into();
        theme.muted_foreground = rgb(if dark { 0xaebdc4 } else { 0x536471 }).into();
        theme.border = rgb(if dark { 0x394951 } else { 0xdbe1e7 }).into();
        theme.input = rgb(if dark { 0x70838c } else { 0x788993 }).into();
        theme.accent = rgb(if dark { 0x1f433f } else { 0xe3f1ee }).into();
        theme.accent_foreground = theme.foreground;
        theme.secondary = rgb(if dark { 0x25343c } else { 0xf8fafb }).into();
        theme.secondary_foreground = theme.foreground;
        theme.secondary_hover = rgb(if dark { 0x32464f } else { 0xe8eff1 }).into();
        theme.secondary_active = theme.accent;
        theme.success = rgb(if dark { 0x94e4b9 } else { 0x236040 }).into();
        theme.danger = rgb(if dark { 0xf2a7a9 } else { 0x9b303b }).into();
        theme.primary = rgb(if dark { 0x176e64 } else { 0x09695e }).into();
        theme.primary_foreground = rgb(0xffffff).into();
        theme.primary_hover = rgb(0x12786c).into();
        theme.primary_active = rgb(0x0b5b52).into();
        theme.ring = rgb(if dark { 0x0cb0a9 } else { 0x2c8b7f }).into();
        theme.scrollbar_show = gpui_component::scroll::ScrollbarShow::Always;
        theme.scrollbar = theme.muted;
        theme.scrollbar_thumb = rgb(if dark { 0x71858a } else { 0x75868b }).into();
        theme.scrollbar_thumb_hover = theme.foreground;
        theme.caret = theme.ring;
        theme.selection = theme.ring.opacity(0.32);
        window.refresh();
    }
}

fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let parent = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let parent = std::env::home_dir().map(|home| home.join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let parent = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")));
    parent.map(|path| path.join("GitDesk"))
}

fn settings_read(file: &str) -> String {
    config_dir()
        .and_then(|dir| fs::read_to_string(dir.join(file)).ok())
        .unwrap_or_default()
}

fn settings_write(file: &str, value: &str) -> git::Result<()> {
    let dir = config_dir().ok_or("No per-user settings directory is available.")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let temp = dir.join(format!("{file}.{}.tmp", std::process::id()));
    if let Err(error) = fs::write(&temp, value).and_then(|()| fs::rename(&temp, dir.join(file))) {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Repositories,
    Changes,
    History,
    Branches,
    PullRequests,
    Settings,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Self::Repositories => "Repositories",
            Self::Changes => "Changes",
            Self::History => "History",
            Self::Branches => "Branches",
            Self::PullRequests => "Pull requests",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Accounts,
    Git,
    Integrations,
}

#[derive(Clone)]
enum Form {
    NewRepository,
    Clone,
    NewBranch,
    RenameBranch(String),
    NewTag(String),
    NewWorktree,
    Remote,
    Identity,
}

impl Form {
    fn title(&self) -> &'static str {
        match self {
            Self::NewRepository => "New repository",
            Self::Clone => "Clone repository",
            Self::NewBranch => "New branch",
            Self::RenameBranch(_) => "Rename branch",
            Self::NewTag(_) => "Create tag",
            Self::NewWorktree => "Create worktree",
            Self::Remote => "Change origin URL",
            Self::Identity => "Set repository identity",
        }
    }
    fn fields(&self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::NewRepository => ("Repository name", Some("Parent folder")),
            Self::Clone => ("Repository URL", Some("Destination folder (must be new)")),
            Self::NewBranch | Self::RenameBranch(_) => ("Branch name", None),
            Self::NewTag(_) => ("Tag name", None),
            Self::NewWorktree => ("New folder path", Some("New branch name")),
            Self::Remote => ("Remote URL", None),
            Self::Identity => ("Name", Some("Email")),
        }
    }
}

#[derive(Default)]
struct Details {
    title: String,
    text: std::rc::Rc<str>,
    conflict: Option<(String, String)>,
    commit_body: String,
    commit_files: Vec<String>,
    commit_file: Option<String>,
    patch: views::PatchIndex,
}

impl Details {
    fn new(title: String, preview: impl Into<git::Preview>) -> Self {
        let preview = preview.into();
        Self {
            title,
            patch: views::PatchIndex::new(&preview),
            text: preview.text.into(),
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CloneSource {
    GitHub,
    Enterprise,
    Url,
}

struct GitDesk {
    page: Page,
    repo: Option<git::Snapshot>,
    recent: Vec<PathBuf>,
    details: Details,
    current_file: Option<(git::FileChange, bool)>,
    history_id: Option<String>,
    branch_selection: Option<(String, bool)>,
    stash_selection: Option<String>,
    pr_selection: Option<git::PullRequest>,
    pull_requests: Option<git::Result<Vec<git::PullRequest>>>,
    pull_task: Option<Task<()>>,
    form: Option<Form>,
    editor: Option<PathBuf>,
    settings_tab: SettingsTab,
    accounts: Option<git::AccountDetails>,
    account_task: Option<Task<()>>,
    message: Entity<InputState>,
    description: Entity<InputState>,
    coauthor: Entity<InputState>,
    show_coauthor: bool,
    filter: Entity<InputState>,
    file_scroll: UniformListScrollHandle,
    history_scroll: UniformListScrollHandle,
    commit_scroll: ScrollHandle,
    field: Entity<InputState>,
    field2: Entity<InputState>,
    clone_source: CloneSource,
    clone_host: Entity<InputState>,
    clone_search: Entity<InputState>,
    clone_repos: Vec<(String, String)>,
    split: bool,
    compact_split: bool,
    more_commit: bool,
    show_repo_actions: bool,
    show_diff_options: bool,
    show_graph: bool,
    show_history_files: bool,
    show_branch_tools: bool,
    form_launcher: Option<FocusHandle>,
    dialog_focus: FocusHandle,
    whitespace: bool,
    appearance: Appearance,
    busy: bool,
    status: String,
    error: bool,
}

impl GitDesk {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = Appearance::from_value(&settings_read("appearance"));
        appearance.apply(window, cx);
        cx.observe_window_appearance(window, |app, window, cx| {
            if app.appearance == Appearance::System {
                app.appearance.apply(window, cx);
            }
        })
        .detach();
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search repositories"));
        let clone_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find a repository"));
        cx.observe(&clone_search, |_, _, cx| cx.notify()).detach();
        cx.observe(&filter, |_app, _, cx| cx.notify()).detach();
        let message =
            cx.new(|cx| InputState::new(window, cx).placeholder("Summary of these changes"));
        cx.observe(&message, |_, _, cx| cx.notify()).detach();
        Self {
            page: Page::Repositories,
            repo: None,
            recent: settings_read("repositories")
                .lines()
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                .collect(),
            details: Details::default(),
            current_file: None,
            history_id: None,
            branch_selection: None,
            stash_selection: None,
            pr_selection: None,
            pull_requests: None,
            pull_task: None,
            form: None,
            editor: Some(settings_read("editor"))
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
            settings_tab: SettingsTab::Accounts,
            accounts: None,
            account_task: None,
            message,
            description: cx.new(|cx| {
                InputState::new(window, cx)
                    .multi_line(true)
                    .rows(3)
                    .placeholder("Optional description")
            }),
            show_coauthor: false,
            coauthor: cx
                .new(|cx| InputState::new(window, cx).placeholder("Name <email@example.com>")),
            filter,
            file_scroll: UniformListScrollHandle::new(),
            history_scroll: UniformListScrollHandle::new(),
            commit_scroll: ScrollHandle::new(),
            field: cx.new(|cx| InputState::new(window, cx)),
            clone_search,
            clone_host: cx.new(|cx| InputState::new(window, cx).placeholder("github.example.com")),
            clone_source: CloneSource::Url,
            clone_repos: Vec::new(),
            field2: cx.new(|cx| InputState::new(window, cx)),
            appearance,
            split: true,
            compact_split: false,
            more_commit: false,
            show_repo_actions: false,
            show_diff_options: false,
            show_graph: false,
            show_history_files: false,
            show_branch_tools: false,
            form_launcher: None,
            dialog_focus: cx.focus_handle(),
            whitespace: false,
            busy: false,
            status: "Ready".into(),
            error: false,
        }
    }

    fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.appearance = appearance;
        appearance.apply(window, cx);
        match settings_write("appearance", appearance.stored()) {
            Ok(()) => self.report(
                format!("Appearance set to {}.", appearance.label()),
                false,
                cx,
            ),
            Err(e) => self.report(
                format!("Appearance applied for this session. Could not save it. {e}"),
                true,
                cx,
            ),
        }
    }

    fn report(&mut self, message: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.status = message.into();
        self.error = error;
        cx.notify();
    }

    fn job<T: Send + 'static>(
        &mut self,
        label: &str,
        window: &Window,
        cx: &mut Context<Self>,
        task: impl FnOnce() -> git::Result<T> + Send + 'static,
        success: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.report(label, false, cx);
        let task = cx.background_executor().spawn(async move { task() });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |app, window, cx| {
                app.busy = false;
                match result {
                    Ok(value) => success(app, value, window, cx),
                    Err(error) => app.report(error, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn root(&self) -> Option<PathBuf> {
        self.repo.as_ref().map(|repo| repo.root.clone())
    }

    fn refresh_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = None;
        let root = self.root();
        let task = cx
            .background_executor()
            .spawn(async move { git::account_details(root.as_deref()) });
        self.account_task = Some(cx.spawn(async move |view, cx| {
            let accounts = task.await;
            let _ = view.update(cx, |app, cx| {
                app.accounts = Some(accounts);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn navigate(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page == self.page || self.busy {
            return;
        }
        self.page = page;
        if page == Page::History {
            self.commit_scroll = ScrollHandle::new();
        }
        self.show_repo_actions = false;
        self.show_diff_options = false;
        if page == Page::Settings && self.settings_tab == SettingsTab::Accounts {
            self.refresh_accounts(cx);
        }
        self.details = Details::default();
        self.current_file = None;
        self.history_id = None;
        self.branch_selection = None;
        self.stash_selection = None;
        self.form = None;
        self.filter.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.set_placeholder(
                match page {
                    Page::Repositories => "Search repositories",
                    Page::Changes => "Filter files",
                    Page::History => "Filter commits",
                    Page::Branches => "Filter branches",
                    Page::PullRequests => "Filter pull requests",
                    _ => "Filter",
                },
                window,
                cx,
            );
        });
        if page == Page::PullRequests
            && self.pull_requests.is_none()
            && self.pull_task.is_none()
            && self
                .repo
                .as_ref()
                .is_some_and(|r| r.origin.is_some() || !r.remote.is_empty())
        {
            self.load_pulls(window, cx);
        } else if page == Page::PullRequests
            && let Some(pr) = &self.pr_selection
        {
            self.inspect_pr_checks(pr.number.clone(), window, cx);
        }
        if let Some(repo) = &self.repo {
            if page == Page::Changes {
                if let Some(file) = repo
                    .files
                    .entries
                    .iter()
                    .find(|f| f.has_conflict())
                    .or(repo.files.entries.first())
                    .cloned()
                {
                    let staged = !file.has_work();
                    self.select_file(file, staged, window, cx);
                }
            } else if page == Page::History {
                if let Some(commit) = repo.commits.first().cloned() {
                    self.select_commit(&commit, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn select_commit(&mut self, commit: &git::Commit, window: &Window, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        let sha = commit.id.clone();
        let subject = commit.subject.clone();
        self.history_scroll = UniformListScrollHandle::new();
        self.show_history_files = false;
        self.history_id = Some(sha.clone());
        self.details = Details::default();
        self.job(
            "Loading commit…",
            window,
            cx,
            move || {
                let names = git::git(
                    &root,
                    &[
                        "show",
                        "--format=",
                        "--name-only",
                        "--no-renames",
                        "-z",
                        &sha,
                    ],
                )?;
                let files: Vec<_> = names
                    .split_terminator('\0')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                let mut args = vec![
                    "show",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--no-color",
                    "--format=%b%x00",
                    &sha,
                    "--",
                ];
                if let Some(file) = files.first() {
                    args.push(file);
                }
                Ok((git::preview(&root, &args)?, files))
            },
            move |app, (output, files), _, cx| {
                let (body, patch) = output.text.split_once('\0').unwrap_or(("", &output.text));
                app.details = Details::new(
                    subject,
                    git::Preview {
                        text: patch.trim_start_matches('\n').to_owned(),
                        truncated: output.truncated,
                    },
                );
                app.details.commit_body = body.trim_end().to_owned();
                app.details.commit_file = files.first().cloned();
                app.details.commit_files = files;
                app.report("Ready", false, cx);
            },
        );
    }

    fn select_commit_file(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let (Some(root), Some(sha)) = (self.root(), self.history_id.clone()) else {
            return;
        };
        self.job(
            "Loading file patch…",
            window,
            cx,
            move || {
                let patch = git::preview(
                    &root,
                    &[
                        "show",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--no-renames",
                        "--no-color",
                        "--format=",
                        &sha,
                        "--",
                        &path,
                    ],
                )?;
                Ok((patch, path))
            },
            |app, (text, path), _, cx| {
                let mut next = Details::new(app.details.title.clone(), text);
                app.show_history_files = false;
                next.commit_file = Some(path);
                next.commit_files = std::mem::take(&mut app.details.commit_files);
                next.commit_body = std::mem::take(&mut app.details.commit_body);
                app.details = next;
                app.report("Ready", false, cx);
            },
        );
    }

    fn use_repo(&mut self, repo: git::Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        let name = repo
            .root
            .file_name()
            .unwrap_or(repo.root.as_os_str())
            .to_string_lossy();
        window.set_window_title(&format!("GitDesk — {name}"));
        self.recent.retain(|p| p != &repo.root);
        self.recent.insert(0, repo.root.clone());
        self.recent.truncate(24);
        let value = self
            .recent
            .iter()
            .filter_map(|p| p.to_str())
            .filter(|p| !p.contains('\n'))
            .collect::<Vec<_>>()
            .join("\n");
        let saved = settings_write("repositories", &value);
        self.file_scroll = UniformListScrollHandle::new();
        self.repo = Some(repo);
        self.pull_task = None;
        self.pull_requests = None;
        self.show_branch_tools = false;
        self.pr_selection = None;
        self.form = None;
        self.page = Page::Repositories;
        self.navigate(Page::Changes, window, cx);
        match saved {
            Ok(()) => self.report("Repository opened.", false, cx),
            Err(error) => self.report(
                format!("Repository opened. Could not save recent repositories. {error}"),
                true,
                cx,
            ),
        }
    }

    fn open(&mut self, path: PathBuf, window: &Window, cx: &mut Context<Self>) {
        self.job(
            "Opening repository…",
            window,
            cx,
            move || git::snapshot(&path),
            Self::use_repo,
        );
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let selected = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Git repository".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(Ok(Some(mut paths))) = selected.await
                && let Some(path) = paths.pop()
            {
                let _ = view.update_in(cx, |app, window, cx| app.open(path, window, cx));
            }
        })
        .detach();
    }

    fn choose_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: cfg!(target_os = "macos"),
            multiple: false,
            prompt: Some("Choose editor application".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(Ok(Some(mut paths))) = selected.await
                && let Some(path) = paths.pop()
            {
                let _ = view.update_in(cx, |app, _, cx| {
                    let Some(value) = path.to_str() else {
                        app.report("This application path cannot be saved as text.", true, cx);
                        return;
                    };
                    match settings_write("editor", value) {
                        Ok(()) => {
                            app.editor = Some(path);
                            app.report("External editor saved.", false, cx);
                        }
                        Err(e) => app.report(e, true, cx),
                    }
                });
            }
        })
        .detach();
    }

    fn launch_editor(&mut self, path: PathBuf, window: &Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        self.external("Opening editor…", window, cx, move |root| {
            #[cfg(target_os = "macos")]
            let mut command = if editor.extension().is_some_and(|ext| ext == "app") {
                let mut app = std::process::Command::new("open");
                app.arg("-a").arg(&editor);
                app
            } else {
                std::process::Command::new(&editor)
            };
            #[cfg(not(target_os = "macos"))]
            let mut command = std::process::Command::new(&editor);
            command
                .current_dir(root)
                .arg(path)
                .spawn()
                .map_err(|e| format!("Could not open editor. {e}"))?;
            Ok(String::new())
        });
    }

    fn replace_snapshot(&mut self, mut snapshot: git::Snapshot, cx: &App) {
        if self.page == Page::Changes {
            snapshot.files.filter(self.filter.read(cx).value().as_ref());
        }
        if self
            .repo
            .as_ref()
            .is_some_and(|old| old.origin != snapshot.origin)
        {
            self.pull_task = None;
            self.pull_requests = None;
            self.pr_selection = None;
        }
        self.repo = Some(snapshot);
    }

    fn refresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.mutate("Refreshing…", window, cx, |_| Ok(String::new()));
    }

    fn mutate(
        &mut self,
        label: &str,
        window: &Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&Path) -> git::Result<String> + Send + 'static,
    ) {
        let Some(root) = self.root() else {
            return;
        };
        self.job(
            label,
            window,
            cx,
            move || Ok((action(&root), git::snapshot(&root))),
            |app, (action, snapshot), _, cx| {
                if let Ok(snapshot) = snapshot.as_ref() {
                    let previous = app
                        .current_file
                        .as_ref()
                        .map(|(file, staged)| (file.path.clone(), *staged));
                    app.current_file = previous.and_then(|(path, staged)| {
                        snapshot
                            .files
                            .entries
                            .iter()
                            .find(|file| {
                                file.path == path
                                    && if staged {
                                        file.has_staged()
                                    } else {
                                        file.has_work()
                                    }
                            })
                            .map(|file| (file.clone(), staged))
                    });
                }
                let failure = action
                    .as_ref()
                    .err()
                    .cloned()
                    .or_else(|| snapshot.as_ref().err().cloned());
                if let Ok(snapshot) = snapshot {
                    app.replace_snapshot(snapshot, cx);
                }
                if matches!(app.form, Some(Form::Identity))
                    && app.page == Page::Settings
                    && app.settings_tab == SettingsTab::Accounts
                {
                    app.refresh_accounts(cx);
                }
                app.details = Details::default();
                app.form = None;
                if let Some(error) = failure {
                    app.report(error, true, cx);
                } else {
                    let result = action.unwrap_or_default();
                    if result.trim().is_empty() {
                        app.report("Repository updated.", false, cx);
                    } else {
                        app.report(result.trim().lines().next().unwrap_or_default(), false, cx);
                    }
                }
            },
        );
    }

    fn command(&mut self, args: Vec<String>, label: &str, window: &Window, cx: &mut Context<Self>) {
        self.mutate(label, window, cx, move |root| {
            git::git(root, &args.iter().map(String::as_str).collect::<Vec<_>>())
        });
    }

    fn confirm(
        &mut self,
        message: &str,
        args: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expected = self.root();
        let choice = window.prompt(
            PromptLevel::Warning,
            message,
            Some("Check the selected repository and branch before continuing."),
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(1) = choice.await {
                let _ = view.update_in(cx, |app, window, cx| {
                    if app.root() == expected {
                        app.command(args, "Running Git…", window, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let expected = self.root();
        let choice = window.prompt(
            PromptLevel::Warning, "Push the current branch?",
            Some("GitDesk will push only the current branch to its configured upstream, or to origin if it is unpublished."),
            &["Cancel", "Push"], cx,
        );
        cx.spawn_in(window, async move |view, cx| {
            if let Ok(1) = choice.await {
                let _ = view.update_in(cx, |app, window, cx| {
                    if app.root() == expected {
                        app.mutate("Pushing branch…", window, cx, git::push_current);
                    }
                });
            }
        })
        .detach();
    }

    fn inspect<T: Into<git::Preview> + Send + 'static>(
        &mut self,
        title: String,
        window: &Window,
        cx: &mut Context<Self>,
        inspect: impl FnOnce(&Path) -> git::Result<T> + Send + 'static,
    ) {
        let Some(root) = self.root() else {
            return;
        };
        self.job(
            "Loading details…",
            window,
            cx,
            move || inspect(&root),
            move |app, text, _, cx| {
                app.details = Details::new(title, text);
                app.report("Ready", false, cx);
            },
        );
    }

    fn select_file(
        &mut self,
        file: git::FileChange,
        staged: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let whitespace = self.whitespace;
        let title = file.path.clone();
        self.current_file = Some((file.clone(), staged));
        self.details = Details::default();
        if file.has_conflict() {
            let Some(root) = self.root() else {
                return;
            };
            self.job(
                "Loading conflict…",
                window,
                cx,
                move || {
                    let text = git::diff(&root, &file, false, false)?;
                    Ok((text, git::conflict_sides(&root, &file.path)?))
                },
                move |app, (text, sides), _, cx| {
                    app.details = Details::new(title, text);
                    app.details.conflict = Some(sides);
                    app.report(
                        "Review both sides before marking the file resolved.",
                        false,
                        cx,
                    );
                },
            );
        } else {
            self.inspect(title, window, cx, move |root| {
                git::diff(root, &file, staged, whitespace)
            });
        }
    }

    fn open_form(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        self.field
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.field2
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.clone_source = CloneSource::Url;
        self.clone_repos.clear();
        self.clone_search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.form_launcher = window.focused(cx);
        self.form = Some(form);
        self.field.focus_handle(cx).focus(window);
        cx.notify();
    }

    fn dismiss_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        if let Some(handle) = self.form_launcher.take() {
            handle.focus(window);
        }
        cx.notify();
    }

    fn change_clone_source(
        &mut self,
        source: CloneSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clone_source = source;
        self.clone_repos.clear();
        self.field
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.clone_search
            .update(cx, |input, cx| input.set_value("", window, cx));
        match source {
            CloneSource::Url => &self.field,
            CloneSource::GitHub => &self.clone_search,
            CloneSource::Enterprise => &self.clone_host,
        }
        .focus_handle(cx)
        .focus(window);
        if source == CloneSource::GitHub {
            self.load_clone_repos(window, cx);
        }
        cx.notify();
    }

    fn load_clone_repos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = match self.clone_source {
            CloneSource::GitHub => "github.com".to_owned(),
            CloneSource::Enterprise => self.clone_host.read(cx).value().trim().to_owned(),
            CloneSource::Url => return,
        };
        self.clone_repos.clear();
        self.field
            .update(cx, |input, cx| input.set_value("", window, cx));
        if host.is_empty()
            || !host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
            || host.starts_with('-')
        {
            self.report(
                "Enter the hostname of your GitHub Enterprise instance.",
                true,
                cx,
            );
            return;
        }
        let root = self.root().unwrap_or_else(std::env::temp_dir);
        self.job(
            "Loading repositories…",
            window,
            cx,
            move || {
                let text = git::run(
                    "gh",
                    &root,
                    &[
                        "api",
                        "--hostname",
                        &host,
                        "user/repos?per_page=100&sort=pushed",
                        "--jq",
                        " .[] | [.full_name, .clone_url] | @tsv",
                    ],
                )?;
                Ok(text
                    .lines()
                    .filter_map(|line| line.split_once('\t'))
                    .map(|(name, url)| (name.to_owned(), url.to_owned()))
                    .collect::<Vec<_>>())
            },
            |app, repos, _, cx| {
                app.clone_repos = repos;
                app.report(
                    format!(
                        "Loaded {} recently pushed repositories.",
                        app.clone_repos.len()
                    ),
                    false,
                    cx,
                );
            },
        );
    }

    fn apply_form(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.clone() else {
            return;
        };
        let a = self.field.read(cx).value().trim().to_owned();
        let b = self.field2.read(cx).value().trim().to_owned();
        if a.is_empty() || (form.fields().1.is_some() && b.is_empty()) {
            self.report("Fill in all fields.", true, cx);
            return;
        }
        match form {
            Form::NewRepository => self.job(
                "Creating repository…",
                window,
                cx,
                move || git::new_repo(Path::new(&b), &a).and_then(|path| git::snapshot(&path)),
                Self::use_repo,
            ),
            Form::Clone => self.job(
                "Cloning repository…",
                window,
                cx,
                move || {
                    if !(a.starts_with("https://")
                        || a.starts_with("ssh://")
                        || a.starts_with("git@"))
                    {
                        return Err("Enter an HTTPS or SSH repository URL.".into());
                    }
                    let destination = Path::new(&b);
                    if !destination.is_absolute() || destination.exists() {
                        return Err("Choose a new absolute destination path.".into());
                    }
                    let parent = destination
                        .parent()
                        .ok_or("Destination has no parent folder.")?;
                    git::git(parent, &["clone", "--", &a, &b])?;
                    git::snapshot(destination)
                },
                Self::use_repo,
            ),
            Form::NewBranch => self.command(
                vec!["switch".into(), "-c".into(), a],
                "Creating branch…",
                window,
                cx,
            ),
            Form::RenameBranch(old) => self.command(
                vec!["branch".into(), "-m".into(), "--".into(), old, a],
                "Renaming branch…",
                window,
                cx,
            ),
            Form::NewTag(commit) => self.command(
                vec!["tag".into(), "--".into(), a, commit],
                "Creating tag…",
                window,
                cx,
            ),
            Form::NewWorktree => self.mutate("Creating worktree…", window, cx, move |path| {
                let destination = Path::new(&a);
                if !destination.is_absolute() || destination.exists() {
                    return Err("Choose a new absolute directory for the worktree.".into());
                }
                git::git(path, &["worktree", "add", "-b", &b, "--", &a])
            }),
            Form::Remote => self.mutate("Updating origin…", window, cx, move |path| {
                let verb = if git::git(path, &["remote", "get-url", "origin"]).is_ok() {
                    "set-url"
                } else {
                    "add"
                };
                git::git(path, &["remote", verb, "--", "origin", &a])
            }),
            Form::Identity => self.mutate("Saving Git identity…", window, cx, move |path| {
                git::git(path, &["config", "--local", "user.name", &a])?;
                git::git(path, &["config", "--local", "user.email", &b])
            }),
        }
    }

    fn commit(&mut self, amend: bool, window: &Window, cx: &mut Context<Self>) {
        let summary = self.message.read(cx).value();
        if summary.trim().is_empty() {
            self.report("Enter a commit summary.", true, cx);
            return;
        }
        let description = self.description.read(cx).value();
        let coauthor = self.coauthor.read(cx).value();
        let mut args = vec!["commit".to_owned()];
        if amend {
            args.push("--amend".into());
        }
        args.extend(["-m".into(), summary.trim().into()]);
        let mut body = description.trim().to_owned();
        if !coauthor.trim().is_empty() {
            let valid = coauthor.split_once('<').is_some_and(|(name, email)| {
                !name.trim().is_empty()
                    && email.ends_with('>')
                    && email.contains('@')
                    && !coauthor.contains(['\r', '\n'])
            });
            if !valid {
                self.report("Enter co-author as Name <email@example.com>.", true, cx);
                return;
            }
            if !body.is_empty() {
                body.push_str("\n\n");
            }
            body.push_str(&format!("Co-authored-by: {}", coauthor.trim()));
        }
        if !body.is_empty() {
            args.extend(["-m".into(), body]);
        }
        let Some(root) = self.root() else {
            return;
        };
        self.job(
            "Committing…",
            window,
            cx,
            move || {
                let output = git::git(&root, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
                Ok((output, git::snapshot(&root)))
            },
            |app, (_output, snapshot), window, cx| {
                for input in [&app.message, &app.description, &app.coauthor] {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                app.show_coauthor = false;
                app.current_file = None;
                app.details = Details::default();
                match snapshot {
                    Ok(repo) => {
                        app.replace_snapshot(repo, cx);
                        app.report("Commit saved.", false, cx);
                    }
                    Err(error) => {
                        app.report(format!("Commit saved. Refresh failed. {error}"), true, cx)
                    }
                }
            },
        );
    }
}

fn main() {
    const APP_ID: &str = "io.github.Jarvis095.GitDesk";
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
            &windows::core::HSTRING::from(APP_ID),
        );
    }
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    Application::new().run(move |cx| {
        cx.text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/InstrumentSans.ttf"
            ))])
            .expect("Could not load the bundled Instrument Sans font");
        gpui_component::init(cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1260.), px(830.)), cx);
        let options = WindowOptions {
            app_id: Some(APP_ID.into()),
            show: !cfg!(windows),
            focus: !cfg!(windows),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("GitDesk".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(850.), px(560.))),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| {
                #[cfg(windows)]
                accessibility::install(window, cx);
                let mut app = GitDesk::new(window, cx);
                if let Some(path) = path {
                    app.open(path, window, cx);
                }
                app
            });
            #[cfg(windows)]
            window.activate_window();
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("Could not open the GitDesk window");
        cx.activate(true);
    });
}
