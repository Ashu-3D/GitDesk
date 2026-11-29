#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod accessibility;
mod branch_path;
mod controls;
mod editors;
mod git;
mod github;
mod icons;
mod update;
mod views;

use gpui::{prelude::*, *};
use gpui_component::{Root, Theme, ThemeMode, input::InputState};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

/// Green and red mean lines added and removed, and nothing else. Each is a light-theme and a
/// dark-theme value: the ink for text, and the fill behind a changed line of a diff.
const ADDED: [u32; 2] = [0x1a7a3d, 0x63c48f];
const REMOVED: [u32; 2] = [0xc04a3a, 0xe88a78];
const ADDED_ROW: [u32; 2] = [0xe3f2e4, 0x142a1c];
const REMOVED_ROW: [u32; 2] = [0xfbe9e4, 0x38201d];

/// The Quarry world's rail is ink in both themes: its ground, its quiet ink and its hover.
const RAIL: u32 = 0x191f1c;
const RAIL_QUIET: u32 = 0xb9c2bb;
const RAIL_HOVER: u32 = 0x2b362f;

/// Body text at 100%. The views write every size relative to it.
const BASE_TEXT: f32 = 14.;
/// The text sizes Settings offers, in percent. 0 follows the operating system.
const TEXT_SIZES: [u32; 5] = [0, 100, 112, 125, 150];
/// The chosen text size, in percent; 0 follows the operating system.
static TEXT_SIZE: AtomicU32 = AtomicU32::new(0);

fn text_scale() -> f32 {
    match TEXT_SIZE.load(Ordering::Relaxed) {
        0 => system_text_scale(),
        percent => percent as f32 / 100.,
    }
}

/// The smallest window that still shows a file list beside a diff. It grows with the text,
/// since larger text needs the same room in larger pixels, and stays within the display.
fn min_window(cx: &App) -> Size<Pixels> {
    let scale = text_scale();
    let wanted = size(px(850. * scale), px(560. * scale));
    match cx.primary_display() {
        Some(display) => {
            let room = display.bounds().size;
            size(
                wanted.width.min(room.width * 0.9),
                wanted.height.min(room.height * 0.85),
            )
        }
        None => wanted,
    }
}

/// The transfer meter in the status bar, the one thing in the window that moves. A redraw
/// of the meter is a redraw of the window, so it moves 30 times a second, not at the
/// display's own rate.
struct Meter {
    started: Instant,
    /// Once Git has reported a figure: the percent the fill eases from and to, and when
    /// that ease began.
    fill: Option<(u8, u8, Instant)>,
    /// The system asked for no motion when the transfer started.
    still: bool,
}

impl Meter {
    const FRAME: Duration = Duration::from_millis(33);
    const EASE: Duration = Duration::from_millis(180);
    /// One pass of the block along the track, while Git has not said how far along it is.
    const TRAVEL: Duration = Duration::from_millis(1200);

    /// Whether the next frame differs from this one.
    fn moving(&self) -> bool {
        !self.still
            && self
                .fill
                .is_none_or(|(from, to, since)| from < to && since.elapsed() < Self::EASE)
    }
}

/// Whether the system asks windows to keep still: "Animation effects" off on Windows, "Reduce
/// motion" on macOS, animations off in GNOME. Anything that cannot be read counts as no.
fn reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        let mut animated = windows::core::BOOL(1);
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&raw mut animated).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        read.is_ok() && !animated.as_bool()
    }
    #[cfg(not(windows))]
    {
        // Asked once: each answer costs a short-lived process.
        static STILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *STILL.get_or_init(|| {
            let (program, args, still) = if cfg!(target_os = "macos") {
                ("defaults", &["read", "com.apple.universalaccess", "reduceMotion"][..], "1")
            } else {
                (
                    "gsettings",
                    &["get", "org.gnome.desktop.interface", "enable-animations"][..],
                    "false",
                )
            };
            std::process::Command::new(program)
                .args(args)
                .output()
                .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == still)
        })
    }
}

/// Windows' Accessibility > Text size, from 100% to 225%. Other systems scale text with the
/// display, which GPUI already follows, so they report 100%.
fn system_text_scale() -> f32 {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
        let mut percent = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                windows::core::w!("Software\\Microsoft\\Accessibility"),
                windows::core::w!("TextScaleFactor"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut percent).cast()),
                Some(&mut size),
            )
        };
        if found.is_ok() {
            return (percent as f32 / 100.).clamp(1., 2.25);
        }
    }
    1.
}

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
        // Quarry: warm paper in the light theme, a green-charcoal inversion in the dark, with
        // one teal marking every action that matters. Added and removed mean green and red.
        theme.font_family = "Archivo".into();
        theme.mono_font_family = "Spline Sans Mono".into();
        theme.font_size = px(BASE_TEXT * text_scale());
        theme.radius = px(8.);
        theme.background = rgb(if dark { 0x121814 } else { 0xf4f3ee }).into();
        theme.foreground = rgb(if dark { 0xe8efea } else { 0x191f1c }).into();
        theme.muted = rgb(if dark { 0x1a231e } else { 0xe9e7de }).into();
        theme.muted_foreground = rgb(if dark { 0x9aa69e } else { 0x66716a }).into();
        theme.border = rgb(if dark { 0x2e3a32 } else { 0xe0ded5 }).into();
        theme.input = rgb(if dark { 0xb9c2bb } else { 0x191f1c }).into();
        theme.accent = rgb(if dark { 0x1d2b23 } else { 0xe0f0e8 }).into();
        theme.accent_foreground = theme.foreground;
        theme.secondary = theme.muted;
        theme.secondary_foreground = theme.foreground;
        theme.secondary_hover = theme.accent;
        theme.secondary_active = theme.border;
        theme.success = rgb(ADDED[usize::from(dark)]).into();
        theme.danger = rgb(REMOVED[usize::from(dark)]).into();
        theme.primary = rgb(if dark { 0x2fbf8f } else { 0x0e8a60 }).into();
        theme.primary_foreground = rgb(if dark { 0x06231a } else { 0xfffefb }).into();
        theme.primary_hover = rgb(if dark { 0x46d9a4 } else { 0x0a7752 }).into();
        theme.primary_active = rgb(if dark { 0x2aa67c } else { 0x08603f }).into();
        theme.ring = rgb(if dark { 0x2fbf8f } else { 0x0e8a60 }).into();
        theme.popover = theme.background;
        theme.popover_foreground = theme.foreground;
        theme.scrollbar_show = gpui_component::scroll::ScrollbarShow::Always;
        theme.scrollbar = theme.background;
        theme.scrollbar_thumb = rgb(if dark { 0x3a453d } else { 0xb9b7ac }).into();
        theme.scrollbar_thumb_hover = theme.foreground;
        theme.caret = theme.foreground;
        theme.selection = theme.ring.opacity(0.28);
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
    Updates,
}

#[derive(Clone)]
enum Form {
    NewRepository,
    Clone,
    /// Starts at the given commit, or at HEAD.
    NewBranch(Option<String>),
    RenameBranch(String),
    NewTag(String),
    NewWorktree,
    Remote,
    Identity,
    /// Signs in to GitHub with a personal access token.
    Token,
}

/// The GitHub sign-in as the window knows it.
enum Account {
    /// The saved sign-in is still being looked up.
    Checking,
    SignedOut,
    SignedIn(github::Session),
}

impl Form {
    fn title(&self) -> &'static str {
        match self {
            Self::Token => "Sign in with a token",
            Self::NewRepository => "New repository",
            Self::Clone => "Clone repository",
            Self::NewBranch(_) => "New branch",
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
            Self::NewBranch(_) | Self::RenameBranch(_) => ("Branch name", None),
            Self::NewTag(_) => ("Tag name", None),
            Self::NewWorktree => ("New folder path", Some("New branch name")),
            Self::Remote => ("Remote URL", None),
            Self::Identity => ("Name", Some("Email")),
            Self::Token => ("Personal access token with the repo scope", None),
        }
    }
}

#[derive(Default)]
struct Details {
    title: String,
    text: std::rc::Rc<str>,
    conflict: Option<(String, String)>,
    /// The conflicted file as it is on disk now, markers and all.
    working: git::WorkingCopy,
    /// Scroll state of the conflict panes: current side, incoming side, working copy.
    conflict_lists: Option<[ListState; 3]>,
    commit_body: String,
    commit_files: Vec<String>,
    commit_file: Option<String>,
    patch: views::PatchIndex,
}

impl Details {
    /// Shows a conflicted file: both sides and the file as it stands.
    fn conflict(&mut self, sides: (String, String), working: git::WorkingCopy) {
        self.conflict_lists = Some([&sides.0, &sides.1, &working.text].map(|text| {
            ListState::new(text.lines().count(), ListAlignment::Top, px(64.))
        }));
        self.conflict = Some(sides);
        self.working = working;
    }

    /// Takes the working copy as read again from disk; nothing moves if it is unchanged.
    fn reload_working(&mut self, working: git::WorkingCopy) {
        if self.working != working
            && let Some(lists) = &self.conflict_lists
        {
            lists[2].reset(working.text.lines().count());
            self.working = working;
        }
    }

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

/// A question the confirmation dialog is waiting on.
struct Confirm {
    message: String,
    detail: String,
    accept: String,
    /// The repository the question was asked about; the answer is dropped if another is open.
    root: Option<PathBuf>,
    /// Where focus was, so it goes back there when the dialog closes.
    back: Option<FocusHandle>,
    then: Box<dyn FnOnce(&mut GitDesk, &mut Window, &mut Context<GitDesk>)>,
}

struct GitDesk {
    page: Page,
    repo: Option<git::Snapshot>,
    recent: Vec<PathBuf>,
    details: Details,
    current_file: Option<(git::FileChange, bool)>,
    /// Rows picked with Ctrl/Cmd-click or Shift-click, as (path, staged). Group actions use
    /// these; the diff still shows `current_file`.
    selected: HashSet<(String, bool)>,
    history_id: Option<String>,
    branch_selection: Option<(String, bool)>,
    stash_selection: Option<String>,
    /// The commit marked bad while the bisect waits for the last good one. Empty once Git
    /// walks, when the list shows the commit to test and the banner asks good or bad.
    bisect_bad: Option<String>,
    account: Account,
    /// How the last look at the sign-in ended: `signed`, `skipped`, or empty on a first run.
    /// It decides whether the window opens on the sign-in screen.
    sign_in_note: String,
    pr_selection: Option<github::PullRequest>,
    pull_requests: Option<git::Result<Vec<github::PullRequest>>>,
    pull_task: Option<Task<()>>,
    form: Option<Form>,
    /// The editor chosen in Settings. Without one, the first detected editor is the default.
    editor: Option<PathBuf>,
    /// Editors detected on this machine.
    found: Vec<editors::Editor>,
    /// Every editor the menus offer: `editor` when it was picked by hand, then `found`.
    editors: std::rc::Rc<[editors::Editor]>,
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
    /// The File actions or Commit actions menu that is open, by its button's id.
    menu: Option<&'static str>,
    /// Focus of the open menu's list, and where focus goes back to when the menu closes.
    menu_focus: FocusHandle,
    menu_return: Option<FocusHandle>,
    show_graph: bool,
    show_history_files: bool,
    show_branch_tools: bool,
    form_launcher: Option<FocusHandle>,
    dialog_focus: FocusHandle,
    confirm: Option<Confirm>,
    confirm_focus: FocusHandle,
    /// Held by the whole window, so keys such as Tab reach it when no control has focus.
    window_focus: FocusHandle,
    whitespace: bool,
    appearance: Appearance,
    busy: bool,
    /// Counts started jobs so a background refresh never overwrites newer state.
    generation: u64,
    sync_task: Option<Task<()>>,
    progress: git::Progress,
    /// Present while a fetch, pull, push or clone is the running job.
    meter: Option<Meter>,
    update: update::Status,
    update_task: Option<Task<()>>,
    status: String,
    error: bool,
}

impl GitDesk {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let menu_focus = cx.focus_handle();
        // Focus changes are reported while the frame is being drawn, when nothing can ask
        // for another frame, so both of these act once the frame is done.
        // Opened from the keyboard, a menu takes focus on its list; it goes on to the first
        // action once the list is on screen.
        cx.on_focus_in(&menu_focus, window, |_, window, cx| {
            cx.defer_in(window, |app, window, cx| {
                if app.menu_focus.is_focused(window) {
                    views::step_focus(&app.menu_focus, false, window, cx);
                }
            });
        })
        .detach();
        // Tabbing or clicking away from an open menu closes it.
        cx.on_focus_out(&menu_focus, window, |_, _, window, cx| {
            cx.defer_in(window, |app, window, cx| {
                if !app.menu_focus.contains_focused(window, cx) {
                    app.close_menu(window, cx);
                }
            });
        })
        .detach();
        // The confirmation dialog takes focus on its frame, then hands it to Cancel, so Enter
        // on a question that was not read loses nothing.
        let confirm_focus = cx.focus_handle();
        cx.on_focus_in(&confirm_focus, window, |_, window, cx| {
            cx.defer_in(window, |app, window, cx| {
                if app.confirm_focus.is_focused(window) {
                    views::step_focus(&app.confirm_focus, false, window, cx);
                }
            });
        })
        .detach();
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
        cx.observe_window_activation(window, |app, window, cx| {
            if window.is_window_active() {
                app.sync(cx);
            }
        })
        .detach();
        cx.spawn(async move |view, cx| {
            let found = cx
                .background_executor()
                .spawn(async { editors::detect() })
                .await;
            let _ = view.update(cx, |app, cx| {
                app.found = found;
                app.editors = editors::list(app.editor.as_deref(), &app.found);
                cx.notify();
            });
        })
        .detach();
        cx.spawn(async move |view, cx| {
            let session = cx
                .background_executor()
                .spawn(async { github::session(&std::env::temp_dir()) })
                .await;
            let _ = view.update(cx, |app, cx| {
                app.account = match session {
                    Some(session) => Account::SignedIn(session),
                    None => Account::SignedOut,
                };
                // A sign-in that has gone away since last time is asked for again.
                let note = match (&app.account, app.sign_in_note.as_str()) {
                    (Account::SignedIn(_), _) => "signed",
                    (_, "skipped") => "skipped",
                    _ => "",
                };
                app.note_sign_in(note);
                cx.notify();
            });
        })
        .detach();
        let editor = Some(settings_read("editor"))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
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
            selected: HashSet::new(),
            history_id: None,
            branch_selection: None,
            stash_selection: None,
            bisect_bad: None,
            account: Account::Checking,
            sign_in_note: settings_read("github").trim().to_owned(),
            pr_selection: None,
            pull_requests: None,
            pull_task: None,
            form: None,
            editors: editors::list(editor.as_deref(), &[]),
            editor,
            found: Vec::new(),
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
            menu: None,
            menu_focus,
            menu_return: None,
            show_graph: false,
            show_history_files: false,
            show_branch_tools: false,
            form_launcher: None,
            dialog_focus: cx.focus_handle(),
            confirm: None,
            confirm_focus,
            window_focus: cx.focus_handle(),
            whitespace: false,
            busy: false,
            generation: 0,
            sync_task: None,
            progress: git::Progress::default(),
            meter: None,
            update: update::Status::default(),
            update_task: None,
            status: "Ready".into(),
            error: false,
        }
    }

    fn set_text_size(&mut self, percent: u32, window: &mut Window, cx: &mut Context<Self>) {
        TEXT_SIZE.store(percent, Ordering::Relaxed);
        self.appearance.apply(window, cx);
        // The window's minimum size is fixed when it opens, so a window now too small for
        // the text is grown here; the new minimum itself applies from the next start.
        let (least, now) = (min_window(cx), window.viewport_size());
        if !window.is_maximized()
            && !window.is_fullscreen()
            && (now.width < least.width || now.height < least.height)
        {
            window.resize(size(now.width.max(least.width), now.height.max(least.height)));
        }
        let _ = settings_write("text-size", &percent.to_string());
        self.report(
            match percent {
                0 => "Text size follows the system.".to_owned(),
                percent => format!("Text size set to {percent}%."),
            },
            false,
            cx,
        );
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
        self.generation += 1;
        git::clear(&self.progress);
        self.report(label, false, cx);
        let task = cx.background_executor().spawn(async move { task() });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |app, window, cx| {
                app.busy = false;
                app.meter = None;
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

    fn session(&self) -> Option<github::Session> {
        match &self.account {
            Account::SignedIn(session) => Some(session.clone()),
            _ => None,
        }
    }

    /// `owner/name` of this repository on github.com, read from its origin remote.
    fn github_slug(&self) -> Option<String> {
        github::slug(self.repo.as_ref()?.origin.as_deref()?)
    }

    /// Whether the window shows the sign-in screen instead of its pages.
    fn wants_sign_in(&self) -> bool {
        match self.account {
            Account::SignedIn(_) => false,
            Account::SignedOut => self.sign_in_note != "skipped",
            // Until the lookup answers, a first run already shows the sign-in screen, so the
            // pages do not flash past on the way to it.
            Account::Checking => self.sign_in_note.is_empty(),
        }
    }

    fn note_sign_in(&mut self, note: &str) {
        if self.sign_in_note != note {
            self.sign_in_note = note.to_owned();
            let _ = settings_write("github", note);
        }
    }

    fn sign_in(&mut self, window: &Window, cx: &mut Context<Self>) {
        let directory = std::env::temp_dir();
        self.job(
            "Waiting for the GitHub sign-in window…",
            window,
            cx,
            move || github::sign_in(&directory),
            Self::signed_in,
        );
    }

    fn signed_in(
        &mut self,
        (session, profile): (github::Session, github::Profile),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.account = Account::SignedIn(session);
        self.note_sign_in("signed");
        self.form = None;
        self.field
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.pull_requests = None;
        self.report(
            format!("Signed in to GitHub as {}.", profile.0),
            false,
            cx,
        );
        self.refresh_accounts(cx);
        if self.page == Page::PullRequests {
            self.load_pulls(window, cx);
        }
    }

    fn skip_sign_in(&mut self, cx: &mut Context<Self>) {
        self.note_sign_in("skipped");
        self.report("Ready", false, cx);
    }

    fn sign_out(&mut self, login: String, window: &Window, cx: &mut Context<Self>) {
        let directory = std::env::temp_dir();
        self.job(
            "Signing out of GitHub…",
            window,
            cx,
            move || {
                github::sign_out(&directory, &login)?;
                // GitHub CLI may still hold a sign-in of its own.
                Ok(github::session(&directory))
            },
            |app, session, _, cx| {
                let remaining = session.is_some();
                app.account = session.map_or(Account::SignedOut, Account::SignedIn);
                // Signing out on purpose is not answered with the sign-in screen.
                app.note_sign_in(if remaining { "signed" } else { "skipped" });
                app.pull_requests = None;
                app.pr_selection = None;
                app.report(
                    if remaining {
                        "Signed out of Git's credential manager. GitHub CLI is still signed in."
                    } else {
                        "Signed out of GitHub."
                    },
                    false,
                    cx,
                );
                app.refresh_accounts(cx);
            },
        );
    }

    fn refresh_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = None;
        let root = self.root();
        let session = self.session();
        let task = cx.background_executor().spawn(async move {
            let profile = match &session {
                Some(session) => github::profile(session),
                None => Err("Not signed in to GitHub.".to_owned()),
            };
            git::account_details(root.as_deref(), profile)
        });
        self.account_task = Some(cx.spawn(async move |view, cx| {
            let accounts = task.await;
            let _ = view.update(cx, |app, cx| {
                app.accounts = Some(accounts);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            // Closing from inside the menu hands focus back to the button that opened it.
            if self.menu_focus.contains_focused(window, cx)
                && let Some(trigger) = &self.menu_return
            {
                trigger.focus(window);
            }
            cx.notify();
        }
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
        self.menu = None;
        if page == Page::Settings && self.settings_tab == SettingsTab::Accounts {
            self.refresh_accounts(cx);
        }
        self.details = Details::default();
        self.current_file = None;
        self.selected.clear();
        self.history_id = None;
        self.branch_selection = None;
        self.stash_selection = None;
        self.bisect_bad = None;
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
            && let Some(pr) = self.pr_selection.clone()
        {
            self.inspect_pr_checks(&pr, window, cx);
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
        // A bisect waiting for its good end takes the click, instead of showing the commit.
        if self.bisect_bad.take().is_some() {
            self.bisect_pick(sha.clone(), window, cx);
            return;
        }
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
        let saved = self.save_recent();
        self.file_scroll = UniformListScrollHandle::new();
        self.repo = Some(repo);
        self.pull_task = None;
        self.pull_requests = None;
        self.show_branch_tools = false;
        self.pr_selection = None;
        self.form = None;
        self.bisect_bad = None;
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
                let _ = view.update_in(cx, |app, _, cx| app.set_editor(path, cx));
            }
        })
        .detach();
    }

    /// Makes `path` the editor behind Open in editor and its shortcut.
    fn set_editor(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(value) = path.to_str() else {
            self.report("This application path cannot be saved as text.", true, cx);
            return;
        };
        match settings_write("editor", value) {
            Ok(()) => {
                self.editors = editors::list(Some(&path), &self.found);
                self.editor = Some(path);
                self.report("External editor saved.", false, cx);
            }
            Err(e) => self.report(e, true, cx),
        }
    }

    /// The editor chosen in Settings, or else the first one found on this machine.
    fn default_editor(&self) -> Option<&editors::Editor> {
        self.editors
            .iter()
            .find(|found| Some(&found.path) == self.editor.as_ref())
            .or(self.editors.first())
    }

    /// Opens a file or folder in `editor`, or in the default editor when none is named.
    fn launch_editor(
        &mut self,
        editor: Option<PathBuf>,
        path: PathBuf,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let editor = editor.or_else(|| self.default_editor().map(|found| found.path.clone()));
        let Some(editor) = editor else {
            return self.report(
                "No editor was found. Choose one in Settings → Integrations.",
                true,
                cx,
            );
        };
        self.external("Opening editor…", window, cx, move |root| {
            editors::open(&editor, root, &path).map(|()| String::new())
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
        if !self.selected.is_empty() {
            let rows: HashSet<(&str, bool)> = snapshot
                .files
                .visible()
                .iter()
                .map(|row| (&snapshot.files.entries[row.index], row.staged))
                .filter(|(file, _)| !file.has_conflict())
                .map(|(file, staged)| (file.path.as_str(), staged))
                .collect();
            self.selected
                .retain(|(path, staged)| rows.contains(&(path.as_str(), *staged)));
        }
        self.repo = Some(snapshot);
    }

    /// Plain click opens the file. Ctrl/Cmd-click adds or removes it from the selection, and
    /// Shift-click selects every row from the open file to this one.
    fn click_file(
        &mut self,
        file: git::FileChange,
        staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = window.modifiers();
        // A conflicted file is never part of a group: staging it would mark it resolved.
        let group = (modifiers.shift || modifiers.secondary()) && !file.has_conflict();
        let anchor = self
            .current_file
            .as_ref()
            .filter(|(file, _)| !file.has_conflict())
            .map(|(file, staged)| (file.path.clone(), *staged));
        if !group {
            self.selected.clear();
            return self.select_file(file, staged, window, cx);
        }
        let clicked = (file.path, staged);
        let range = self.repo.as_ref().filter(|_| modifiers.shift).and_then(|repo| {
            let rows = repo.files.visible();
            let row = |ix: usize| (&repo.files.entries[rows[ix].index], rows[ix].staged);
            let position = |(path, staged): &(String, bool)| {
                (0..rows.len()).find(|&ix| row(ix).1 == *staged && row(ix).0.path == *path)
            };
            let (from, to) = (position(anchor.as_ref()?)?, position(&clicked)?);
            Some(
                (from.min(to)..=from.max(to))
                    .map(row)
                    .filter(|(file, _)| !file.has_conflict())
                    .map(|(file, staged)| (file.path.clone(), staged))
                    .collect(),
            )
        });
        if let Some(range) = range {
            self.selected = range;
        } else {
            if self.selected.is_empty() {
                self.selected.extend(anchor);
            }
            if !self.selected.remove(&clicked) {
                self.selected.insert(clicked);
            }
        }
        cx.notify();
    }

    /// How many selected rows a group action on this row covers: the selected rows on the same
    /// side when the row is part of a selection of several, otherwise just this row.
    fn group_size(&self, path: &str, staged: bool) -> usize {
        if self.selected.len() > 1 && self.selected.contains(&(path.to_owned(), staged)) {
            self.selected.iter().filter(|row| row.1 == staged).count()
        } else {
            1
        }
    }

    /// The files behind [`Self::group_size`].
    fn group(&self, file: &git::FileChange, staged: bool) -> Vec<git::FileChange> {
        match &self.repo {
            Some(repo) if self.group_size(&file.path, staged) > 1 => repo
                .files
                .entries
                .iter()
                .filter(|entry| self.selected.contains(&(entry.path.clone(), staged)))
                .cloned()
                .collect(),
            _ => vec![file.clone()],
        }
    }

    /// Moves a row, or the selection it belongs to, into the commit or back out of it.
    fn include(
        &mut self,
        file: &git::FileChange,
        staged: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<String> = self
            .group(file, staged)
            .into_iter()
            .map(|file| file.path)
            .collect();
        let label = match (staged, paths.len()) {
            (true, 1) => "Unstaging file…",
            (true, _) => "Unstaging files…",
            (false, 1) => "Staging file…",
            (false, _) => "Staging files…",
        };
        self.mutate(label, window, cx, move |root| {
            if staged {
                git::unstage(root, &paths)
            } else {
                git::stage(root, &paths)
            }
        });
    }

    /// Starts showing transfer progress until the running job ends, and returns the handle the
    /// job reports through.
    fn watch_progress(&mut self, cx: &mut Context<Self>) -> git::Progress {
        // A job already running keeps the window; this transfer will not start.
        if !self.busy {
            self.meter = Some(Meter {
                started: Instant::now(),
                fill: None,
                still: reduced_motion(),
            });
        }
        let progress = self.progress.clone();
        cx.spawn(async move |view, cx| {
            let mut shown = None;
            // Git is asked a few times a second; while the meter moves, once a frame.
            let mut wait = Duration::from_millis(120);
            let mut moved = false;
            loop {
                cx.background_executor().timer(wait).await;
                let latest = git::latest(&progress);
                let changed = latest != shown;
                shown = latest;
                let percent = shown.as_ref().and_then(|transfer| transfer.percent);
                let running = view.update(cx, |app, cx| {
                    let mut moving = false;
                    if let Some(meter) = &mut app.meter {
                        if changed && let Some(percent) = percent {
                            // Git counts each phase from zero again; the fill starts over
                            // with it instead of running backwards.
                            let reached = meter.fill.map_or(0, |(_, to, _)| to);
                            let from = if percent < reached { 0 } else { reached };
                            meter.fill = Some((from, percent, Instant::now()));
                        }
                        moving = meter.moving();
                    }
                    // One more frame after the last moving one, to land on the final figure.
                    if changed || moving || moved {
                        cx.notify();
                    }
                    moved = moving;
                    app.busy
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
                wait = if moved { Meter::FRAME } else { Duration::from_millis(120) };
            }
        })
        .detach();
        self.progress.clone()
    }

    /// Runs a Git command that talks to a remote, with its progress in the status bar.
    fn transfer(&mut self, args: &[&str], label: &str, window: &Window, cx: &mut Context<Self>) {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let progress = self.watch_progress(cx);
        self.mutate(label, window, cx, move |root| {
            let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
            args.push("--progress");
            git::transfer(root, &args, &progress)
        });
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
                    app.reselect(snapshot);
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
        self.ask(
            message,
            "Check the selected repository and branch before continuing.",
            "Continue",
            window,
            cx,
            move |app, window, cx| app.command(args, "Running Git…", window, cx),
        );
    }

    /// Asks before a change that is hard to undo, then runs it if the same repository is open.
    fn ask(
        &mut self,
        message: &str,
        detail: &str,
        accept: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.confirm = Some(Confirm {
            message: message.into(),
            detail: detail.into(),
            accept: accept.into(),
            root: self.root(),
            back: window.focused(cx),
            then: Box::new(then),
        });
        self.confirm_focus.focus(window);
        cx.notify();
    }

    /// Closes the confirmation dialog and, on a yes, runs what it was asked about.
    fn answer(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        if let Some(back) = &confirm.back {
            back.focus(window);
        }
        if accept && self.root() == confirm.root {
            (confirm.then)(self, window, cx);
        }
        cx.notify();
    }

    fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.transfer(&["fetch", "--all", "--prune"], "Fetching…", window, cx);
    }

    /// Fast-forwards when possible. Diverged branches are reconciled only after confirmation.
    fn pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let pull = |app: &mut Self, mode: &str, window: &mut Window, cx: &mut Context<Self>| {
            app.transfer(&["pull", mode, "--no-edit"], "Pulling commits…", window, cx);
        };
        if repo.ahead == 0 || repo.behind == 0 {
            return pull(self, "--ff-only", window, cx);
        }
        let message = format!("Pull {} into {}?", repo.upstream, repo.branch);
        let detail = format!(
            "Your branch and {} have each moved on. Git will combine them by merging, or by rebasing if this repository is configured to. You have {} local and {} remote commits.",
            repo.upstream, repo.ahead, repo.behind
        );
        self.ask(
            &message,
            &detail,
            "Pull",
            window,
            cx,
            move |app, window, cx| pull(app, "--ff", window, cx),
        );
    }

    fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(
            "Push the current branch?",
            "GitDesk will push only the current branch to its configured upstream, or to origin if it is unpublished.",
            "Push",
            window,
            cx,
            |app, window, cx| {
                let progress = app.watch_progress(cx);
                app.mutate("Pushing branch…", window, cx, move |root| {
                    git::push_current(root, false, &progress)
                })
            },
        );
    }

    fn force_push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let message = format!("Force push {}?", repo.branch);
        let detail = format!(
            "This replaces {} with your branch and removes {} commits from it that you do not have. Git refuses if the remote changed since your last fetch.",
            repo.upstream, repo.behind
        );
        self.ask(
            &message,
            &detail,
            "Force push",
            window,
            cx,
            |app, window, cx| {
                let progress = app.watch_progress(cx);
                app.mutate("Force pushing branch…", window, cx, move |root| {
                    git::push_current(root, true, &progress)
                })
            },
        );
    }

    /// Marks the chosen commit as the first bad one, ready for the last good one to be picked.
    fn bisect_start(&mut self, bad: String, window: &Window, cx: &mut Context<Self>) {
        // Git checks out other commits while it searches, and local changes stop it halfway.
        if self.repo.as_ref().is_some_and(|repo| !repo.files.entries.is_empty()) {
            self.report("Commit or stash your changes before a bisect.", true, cx);
            return;
        }
        self.bisect_bad = Some(bad.clone());
        self.command(
            vec!["bisect".into(), "start".into(), bad],
            "Starting bisect…",
            window,
            cx,
        );
    }

    /// Marks the clicked commit as the last good one, which starts the walk to the culprit.
    fn bisect_pick(&mut self, good: String, window: &Window, cx: &mut Context<Self>) {
        self.bisect_bad = None;
        self.mutate("Starting the bisect search…", window, cx, move |root| {
            bisect_step(root, &["bisect", "good", good.as_str()])
        });
    }

    /// Answers the tested commit: it either works and the walk goes on, or it broke and Git
    /// names the culprit.
    fn bisect_mark(&mut self, good: bool, window: &Window, cx: &mut Context<Self>) {
        let word = if good { "good" } else { "bad" };
        self.mutate("Testing the checked-out commit…", window, cx, move |root| {
            bisect_step(root, &["bisect", word])
        });
    }

    /// Ends the search without a culprit and puts the branch back.
    fn bisect_abort(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.bisect_bad = None;
        self.mutate("Ending the bisect…", window, cx, |root| {
            git::git(root, &["bisect", "reset"])
        });
    }

    /// Puts the backup of the last discard back into the working tree.
    fn restore_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(
            "Restore the last discarded changes?",
            "GitDesk reapplies the backup it made at the last discard. Files it kept are overwritten with what the backup holds, and the backup stays in place until the next discard.",
            "Restore",
            window,
            cx,
            move |app, window, cx| {
                app.mutate("Restoring discarded changes…", window, cx, |root| {
                    git::git(root, &["stash", "apply", "--quiet", "refs/gitdesk/undo"])
                        .map(|_| "Discarded changes are back.".to_owned())
                })
            },
        );
    }

    /// Discards a row, or the selection it belongs to. An unstaged row loses its working-tree
    /// changes; a staged row goes back to the last commit.
    fn discard_file(
        &mut self,
        file: &git::FileChange,
        staged: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = self.group(file, staged);
        let (message, detail) = match (staged, files.as_slice()) {
            (true, [file]) if file.index == 'A' => (
                format!("Delete {}?", file.path),
                "This file is new in the commit you are preparing. It will be permanently deleted.",
            ),
            (true, [file]) => (
                format!("Discard changes to {}?", file.path),
                "The file goes back to the last commit. Its staged changes, and any unstaged edits to it, will be permanently lost.",
            ),
            (true, files) => (
                format!("Discard changes to {} files?", files.len()),
                "The selected files go back to the last commit. Their staged changes, and any unstaged edits to them, will be permanently lost, and selected new files will be deleted.",
            ),
            (false, [file]) if file.index == '?' => (
                format!("Delete {}?", file.path),
                "This new file is not in Git. It will be permanently deleted.",
            ),
            (false, [file]) => (
                format!("Discard changes to {}?", file.path),
                "Unstaged edits to this file will be permanently lost. Staged changes are kept.",
            ),
            (false, files) => (
                format!("Discard changes to {} files?", files.len()),
                "Unstaged edits to the selected files will be permanently lost, and selected new files will be deleted. Staged changes are kept.",
            ),
        };
        self.ask(
            &message,
            detail,
            "Discard",
            window,
            cx,
            move |app, window, cx| {
                app.mutate("Discarding changes…", window, cx, move |root| {
                    if staged {
                        git::discard_staged(root, &files)
                    } else {
                        git::discard(root, &files)
                    }
                })
            },
        );
    }

    fn discard_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        let files = &repo.files.entries;
        let untracked = files.iter().filter(|file| file.index == '?').count();
        let edited = files.iter().filter(|file| file.has_work()).count() - untracked;
        let detail = format!(
            "Unstaged edits to {edited} tracked files will be permanently lost and {untracked} new files will be permanently deleted. Staged changes are kept."
        );
        self.ask(
            "Discard all unstaged changes?",
            &detail,
            "Discard all",
            window,
            cx,
            move |app, window, cx| {
                app.mutate("Discarding changes…", window, cx, move |root| {
                    if edited > 0 {
                        git::git(root, &["restore", "--worktree", "--", "."])?;
                    }
                    if untracked > 0 {
                        git::git(root, &["clean", "-f", "-d"])?;
                    }
                    Ok(String::new())
                })
            },
        );
    }

    fn save_recent(&self) -> git::Result<()> {
        let value = self
            .recent
            .iter()
            .filter_map(|p| p.to_str())
            .filter(|p| !p.contains('\n'))
            .collect::<Vec<_>>()
            .join("\n");
        settings_write("repositories", &value)
    }

    fn remove_recent(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.recent.retain(|recent| recent != path);
        match self.save_recent() {
            Ok(()) => self.report("Removed from the list. The folder is untouched.", false, cx),
            Err(error) => self.report(error, true, cx),
        }
    }

    fn check_updates(&mut self, announce: bool, cx: &mut Context<Self>) {
        self.update = update::Status::Checking;
        let work = cx.background_executor().spawn(async { update::check() });
        self.update_task = Some(cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |app, cx| {
                app.update = match result {
                    Ok(Some(tag)) => {
                        if announce && !app.busy {
                            app.report(
                                format!(
                                    "GitDesk {tag} is available. Get it from Settings → Updates."
                                ),
                                false,
                                cx,
                            );
                        }
                        update::Status::Available(tag)
                    }
                    Ok(None) => update::Status::Current,
                    Err(error) => update::Status::Failed(error),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn install_update(&mut self, tag: String, window: &mut Window, cx: &mut Context<Self>) {
        let message = format!("Install GitDesk {tag}?");
        self.ask(
            &message,
            "GitDesk will download the installer, verify it, and close so the update can be installed. Unsaved commit messages are lost.",
            "Install",
            window,
            cx,
            move |app, window, cx| {
                app.job(
                    "Downloading update…",
                    window,
                    cx,
                    move || update::install(&tag),
                    |_, (), _, cx| cx.quit(),
                );
            },
        );
    }

    /// Keeps the selected row when the refreshed status still has it.
    fn reselect(&mut self, snapshot: &git::Snapshot) {
        self.current_file = self.current_file.take().and_then(|(file, staged)| {
            snapshot
                .files
                .entries
                .iter()
                .find(|entry| {
                    entry.path == file.path
                        && if staged {
                            entry.has_staged()
                        } else {
                            entry.has_work()
                        }
                })
                .map(|entry| (entry.clone(), staged))
        });
    }

    /// Reloads status and the open diff without blocking the window, as when returning from
    /// an editor. The result is dropped if any job started in the meantime.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        if self.busy || self.form.is_some() || self.sync_task.is_some() {
            return;
        }
        let generation = self.generation;
        let whitespace = self.whitespace;
        let selected = self
            .current_file
            .clone()
            .filter(|_| self.page == Page::Changes);
        let work = cx.background_executor().spawn(async move {
            let snapshot = git::snapshot(&root)?;
            let file = selected.and_then(|(file, staged)| {
                let file = snapshot.files.entries.iter().find(|entry| {
                    entry.path == file.path
                        && if staged {
                            entry.has_staged()
                        } else {
                            entry.has_work()
                        }
                })?;
                Some((file, staged))
            });
            // A conflicted file shows its working copy, which an editor may have changed.
            let (diff, working) = match file {
                Some((file, _)) if file.has_conflict() => {
                    (None, Some(git::working_copy(&root, &file.path)))
                }
                Some((file, staged)) => (git::diff(&root, file, staged, whitespace).ok(), None),
                None => (None, None),
            };
            Ok::<_, String>((snapshot, diff, working))
        });
        self.sync_task = Some(cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |app, cx| {
                app.sync_task = None;
                let (snapshot, diff, working) = match result {
                    Ok(loaded) => loaded,
                    Err(error) => {
                        if !app.busy && app.generation == generation {
                            app.report(error, true, cx);
                        }
                        return;
                    }
                };
                if app.busy
                    || app.generation != generation
                    || app.form.is_some()
                    || app.root().as_ref() != Some(&snapshot.root)
                {
                    return;
                }
                let had_selection = app.current_file.is_some();
                app.reselect(&snapshot);
                match (&app.current_file, diff) {
                    (Some((file, _)), Some(diff)) if *diff.text != *app.details.text => {
                        app.details = Details::new(file.path.clone(), diff);
                    }
                    (None, _) if had_selection => app.details = Details::default(),
                    _ => {}
                }
                if let Some(working) = working {
                    app.details.reload_working(working);
                }
                app.replace_snapshot(snapshot, cx);
                cx.notify();
            });
        }));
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
                    let sides = git::conflict_sides(&root, &file.path)?;
                    Ok((text, sides, git::working_copy(&root, &file.path)))
                },
                move |app, (text, sides, working), _, cx| {
                    app.details = Details::new(title, text);
                    app.report(
                        match working.conflicts {
                            0 => "No conflict markers are left. Mark the file resolved when it is ready.".to_owned(),
                            1 => "1 conflict to resolve. Choose a side, or edit the file in your editor.".to_owned(),
                            n => format!("{n} conflicts to resolve. Choose a side, or edit the file in your editor."),
                        },
                        false,
                        cx,
                    );
                    app.details.conflict(sides, working);
                },
            );
        } else {
            self.inspect(title, window, cx, move |root| {
                git::diff(root, &file, staged, whitespace)
            });
        }
    }

    /// Counts the conflicts in the file again, since an editor may have changed it since it
    /// was loaded, then asks before staging it as resolved.
    fn mark_resolved(&mut self, path: String, window: &Window, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        let file = path.clone();
        self.job(
            "Checking the file for conflict markers…",
            window,
            cx,
            move || Ok(git::working_copy(&root, &file)),
            move |app, working, window, cx| {
                let (message, detail) = match working.conflicts {
                    0 => (
                        format!("Mark {path} as resolved?"),
                        "Git stages the file as it is now.",
                    ),
                    left => (
                        if left == 1 {
                            format!("{path} still has 1 conflict. Mark it as resolved anyway?")
                        } else {
                            format!("{path} still has {left} conflicts. Mark it as resolved anyway?")
                        },
                        "The conflict markers would be committed as part of the file.",
                    ),
                };
                if app.details.title == path {
                    app.details.reload_working(working);
                }
                app.report("Ready", false, cx);
                let args = vec!["add".to_owned(), "--".to_owned(), path];
                app.ask(&message, detail, "Mark resolved", window, cx, move |app, w, cx| {
                    app.command(args, "Running Git…", w, cx)
                });
            },
        );
    }

    fn open_form(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        // A token is typed as a password is: hidden.
        let secret = matches!(form, Form::Token);
        self.field.update(cx, |input, cx| {
            input.set_masked(secret, window, cx);
            input.set_value("", window, cx)
        });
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
        if matches!(self.form.take(), Some(Form::Token)) {
            // A token that was typed but not used does not stay behind in the field.
            self.field
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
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
        let session = self.session();
        self.job(
            "Loading repositories…",
            window,
            cx,
            move || {
                // github.com is listed with the app's own sign-in. An Enterprise host is
                // still reached through GitHub CLI, which holds the sign-in for it.
                if host == "github.com" {
                    return github::repositories(&session.ok_or(github::SIGNED_OUT)?);
                }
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
            Form::Clone => {
                let progress = self.watch_progress(cx);
                self.job(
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
                        let clone = ["clone", "--progress", "--", &a, &b];
                        git::transfer(parent, &clone, &progress)?;
                        git::snapshot(destination)
                    },
                    Self::use_repo,
                )
            }
            Form::NewBranch(start) => self.command(
                ["switch".into(), "-c".into(), a]
                    .into_iter()
                    .chain(start)
                    .collect(),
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
            Form::Token => {
                let directory = std::env::temp_dir();
                self.job(
                    "Checking the token with GitHub…",
                    window,
                    cx,
                    move || github::sign_in_with_token(&directory, &a),
                    Self::signed_in,
                );
            }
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

actions!(
    gitdesk,
    [
        ShowChanges,
        ShowHistory,
        ShowRepositories,
        ShowBranches,
        ShowSettings,
        CreateBranch,
        CreatePullRequest,
        FetchRemote,
        PullCommits,
        PushCommits,
        OpenEditor,
        OpenTerminal,
        ShowInFileManager,
        ViewOnGitHub,
        Quit
    ]
);

/// One step of the bisect walk: Git checks out the next commit to test, or the walk ends and
/// the culprit is named. Git tells its next step on stderr, which a successful run drops, so
/// the report asks Git what it has checked out.
fn bisect_step(root: &Path, args: &[&str]) -> git::Result<String> {
    let report = git::git(root, args)?;
    if let Some(sha) = git::first_bad_commit(&report) {
        let culprit = git::git(root, &["show", "-s", "--format=%s", sha])?;
        git::git(root, &["bisect", "reset"])?;
        return Ok(format!("Found it. First bad commit: {}", culprit.trim()));
    }
    let tested = git::git(root, &["show", "-s", "--format=%s", "HEAD"])?.trim().to_owned();
    Ok(format!("Now testing {tested}"))
}

/// The menu bar. macOS shows it; elsewhere the same commands live in the window.
fn menus(cx: &mut App) {
    use gpui_component::input;
    cx.on_action(|_: &Quit, cx| cx.quit());
    #[cfg(target_os = "macos")]
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus(vec![
        Menu {
            name: "GitDesk".into(),
            items: vec![
                MenuItem::action("Settings…", ShowSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action("Quit GitDesk", Quit),
            ],
        },
        Menu {
            name: "Edit".into(),
            items: vec![
                MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
                MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
                MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
                MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
                MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            ],
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Changes", ShowChanges),
                MenuItem::action("History", ShowHistory),
                MenuItem::action("Branches", ShowBranches),
                MenuItem::separator(),
                MenuItem::action("Repositories", ShowRepositories),
            ],
        },
        Menu {
            name: "Repository".into(),
            items: vec![
                MenuItem::action("Fetch", FetchRemote),
                MenuItem::action("Pull", PullCommits),
                MenuItem::action("Push", PushCommits),
                MenuItem::separator(),
                MenuItem::action("Open in Editor", OpenEditor),
                MenuItem::action("Open in Terminal", OpenTerminal),
                MenuItem::action("Show in File Manager", ShowInFileManager),
                MenuItem::action("View on GitHub", ViewOnGitHub),
            ],
        },
        Menu {
            name: "Branch".into(),
            items: vec![
                MenuItem::action("New Branch…", CreateBranch),
                MenuItem::action("Create Pull Request", CreatePullRequest),
            ],
        },
    ]);
}

/// Binds a window-wide shortcut. Text fields keep their own meaning for the same keys.
fn shortcut<A: Action>(
    cx: &mut App,
    keys: &str,
    action: A,
    window: AnyWindowHandle,
    view: &WeakEntity<GitDesk>,
    needs_repository: bool,
    run: fn(&mut GitDesk, &mut Window, &mut Context<GitDesk>),
) {
    cx.bind_keys([KeyBinding::new(keys, action, None)]);
    let view = view.clone();
    cx.on_action(move |_: &A, cx| {
        let _ = window.update(cx, |_, window, cx| {
            let _ = view.update(cx, |app, cx| {
                if app.repo.is_some() || !needs_repository {
                    run(app, window, cx);
                }
            });
        });
    });
}

fn shortcuts(cx: &mut App, window: AnyWindowHandle, view: &WeakEntity<GitDesk>) {
    shortcut(cx, "secondary-1", ShowChanges, window, view, true, |app, w, cx| {
        app.navigate(Page::Changes, w, cx)
    });
    shortcut(cx, "secondary-2", ShowHistory, window, view, true, |app, w, cx| {
        app.navigate(Page::History, w, cx)
    });
    shortcut(cx, "secondary-b", ShowBranches, window, view, true, |app, w, cx| {
        app.navigate(Page::Branches, w, cx)
    });
    shortcut(cx, "secondary-t", ShowRepositories, window, view, false, |app, w, cx| {
        app.navigate(Page::Repositories, w, cx)
    });
    shortcut(cx, "secondary-,", ShowSettings, window, view, false, |app, w, cx| {
        app.navigate(Page::Settings, w, cx)
    });
    shortcut(cx, "secondary-shift-n", CreateBranch, window, view, true, |app, w, cx| {
        app.open_form(Form::NewBranch(None), w, cx)
    });
    shortcut(cx, "secondary-r", CreatePullRequest, window, view, true, |app, _, cx| {
        app.create_pull_request(cx)
    });
    shortcut(cx, "secondary-shift-t", FetchRemote, window, view, true, GitDesk::fetch);
    shortcut(cx, "secondary-shift-p", PullCommits, window, view, true, GitDesk::pull);
    shortcut(cx, "secondary-p", PushCommits, window, view, true, GitDesk::push);
    shortcut(cx, "secondary-shift-a", OpenEditor, window, view, true, |app, w, cx| {
        if let Some(root) = app.root() {
            app.launch_editor(None, root, w, cx);
        }
    });
    shortcut(cx, "secondary-`", OpenTerminal, window, view, true, |app, w, cx| {
        app.open_terminal(w, cx)
    });
    shortcut(cx, "secondary-shift-f", ShowInFileManager, window, view, true, |app, w, cx| {
        app.reveal(None, w, cx)
    });
    shortcut(cx, "secondary-shift-g", ViewOnGitHub, window, view, true, |app, _, cx| {
        app.view_on_github("", cx)
    });
}


/// The embedded rail icons, served to gpui's svg loader by path.
struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        match path {
            "icons/folder.svg" => Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icons/folder.svg"
            ) as &[u8]))),
            "icons/file-text.svg" => Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icons/file-text.svg"
            ) as &[u8]))),
            "icons/clock.svg" => Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icons/clock.svg"
            ) as &[u8]))),
            "icons/git-branch.svg" => Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icons/git-branch.svg"
            ) as &[u8]))),
            "icons/git-pull-request.svg" => Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icons/git-pull-request.svg"
            ) as &[u8]))),
            "icons/settings.svg" => Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/icons/settings.svg"
            ) as &[u8]))),
            _ => Ok(None),
        }
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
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
    Application::new().with_assets(EmbeddedAssets).run(move |cx| {
        cx.text_system()
            .add_fonts(
                [
                    &include_bytes!("../assets/fonts/Archivo-400.ttf")[..],
                    include_bytes!("../assets/fonts/Archivo-500.ttf"),
                    include_bytes!("../assets/fonts/Archivo-600.ttf"),
                    include_bytes!("../assets/fonts/Archivo-700.ttf"),
                    include_bytes!("../assets/fonts/SplineSansMono-Regular.ttf"),
                    include_bytes!("../assets/fonts/SplineSansMono-Medium.ttf"),
                ]
                .map(std::borrow::Cow::Borrowed)
                .into(),
            )
            .expect("Could not load the bundled fonts");
        gpui_component::init(cx);
        cx.set_global(controls::KeyboardFocus::default());
        // Tab is bound as an action, so it never reaches key listeners; it is observed here.
        cx.observe_keystrokes(|event, window, cx| {
            if event.keystroke.key == "tab" && !cx.global::<controls::KeyboardFocus>().0 {
                cx.set_global(controls::KeyboardFocus(true));
                window.refresh();
            }
        })
        .detach();
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        // Read before the window opens: its minimum size depends on the text size.
        TEXT_SIZE.store(
            settings_read("text-size").trim().parse().unwrap_or(0),
            Ordering::Relaxed,
        );
        let least = min_window(cx);
        let bounds = Bounds::centered(
            None,
            size(px(1260.).max(least.width), px(830.).max(least.height)),
            cx,
        );
        // The screen-reader bridge on Windows and macOS has to attach before the window is
        // first shown, so the window opens hidden there and is shown once the bridge is in.
        let hidden = cfg!(any(windows, target_os = "macos"));
        let options = WindowOptions {
            app_id: Some(APP_ID.into()),
            show: !hidden,
            focus: !hidden,
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("GitDesk".into()),
                ..Default::default()
            }),
            window_min_size: Some(least),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| {
                accessibility::install(window, cx);
                let mut app = GitDesk::new(window, cx);
                if let Some(path) = path {
                    app.open(path, window, cx);
                }
                app.check_updates(true, cx);
                app
            });
            shortcuts(cx, window.window_handle(), &view.downgrade());
            menus(cx);
            if hidden {
                window.activate_window();
            }
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("Could not open the GitDesk window");
        cx.activate(true);
    });
}
