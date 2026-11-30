use super::*;
use crate::controls::{Button, Input, KeyboardFocus, OneLine, field_fill, readable};
use std::rc::Rc;
use gpui_component::{
    ActiveTheme, Disableable, Sizable,
    slider::Slider,
    button::ButtonVariants,
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    popover::Popover,
    input::{IndentInline, OutdentInline, Textarea},
    scroll::{Scrollable, ScrollableElement, Scrollbar},
};

/// Sizes in this file are written in pixels at the default text size and drawn in rems, so
/// the whole window grows with the text size chosen in Settings. `gpui::px` stays for the
/// few sizes that must not scale.
fn px(pixels: f32) -> Rems {
    rems(pixels / BASE_TEXT)
}

/// The same length in real pixels at the current text size, for measuring and comparing.
fn scaled(pixels: f32, cx: &App) -> Pixels {
    cx.theme().font_size * (pixels / BASE_TEXT)
}

/// The display face: headings and the fields of the top bar.
const DISPLAY: &str = "Archivo";
/// Height of one row in every list.
const ROW: f32 = 35.;
/// Text size and row height of code in a diff.
const CODE_SIZE: f32 = 13.;
/// 24px, so each line's staging box is a 24px target.
const CODE_ROW: f32 = 24.;
/// The summary line Git tools show in full.
const SUMMARY_LENGTH: usize = 72;
/// Right padding of a scrolling list, so nothing sits under its scrollbar.
const GUTTER: f32 = 22.;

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
fn plural(count: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        grouped_count(count),
        if count == 1 { one } else { many }
    )
}

fn heading(label: impl Into<SharedString>) -> Div {
    let label = label.into();
    div()
        .font_family(DISPLAY)
        .text_size(px(24.))
        .line_height(px(28.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(readable(format!("heading-{label}"), label))
}
/// A line about one of GitHub's rules for the branch, edged in the warning colour, or in the
/// danger colour when it stops the commit.
fn rule_note(id: impl Into<SharedString>, text: String, stops: bool, cx: &App) -> Div {
    column()
        .gap_1()
        .items_start()
        .pl_2()
        .border_l_2()
        .border_color(if stops { cx.theme().danger } else { cx.theme().warning })
        .text_size(px(13.))
        .line_height(px(18.))
        .child(readable(id, text))
}

fn caption(label: impl Into<SharedString>, cx: &App) -> Div {
    let value = label.into();
    div()
        .text_size(px(13.))
        .line_height(px(18.))
        .text_color(cx.theme().muted_foreground)
        .child(readable(format!("caption-{value}"), value))
}
#[track_caller]
fn scroller(id: &'static str) -> Scrollable<Stateful<Div>> {
    column().id(id).flex_1().min_h_0().overflow_y_scrollbar()
}
/// A heading inside a list or a pane, or the one line an empty list shows.
fn section(label: impl Into<SharedString>, cx: &App) -> Div {
    let label = label.into();
    div()
        .px_3()
        .pt_3()
        .pb_1()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(13.))
        .text_color(cx.theme().muted_foreground)
        .child(readable(format!("heading-{label}"), label))
}
fn empty(title: &str, help: &str, cx: &App) -> Div {
    column()
        .p_6()
        .gap_1()
        .child(heading(title.to_owned()))
        .child(caption(help.to_owned(), cx))
}
/// The structural rule between regions, drawn in the ink itself.
fn rule(cx: &App) -> Hsla {
    cx.theme().foreground
}
/// Text colours of a list row: its ink and the quieter one. A selected row is inverted.
fn row_inks(selected: bool, cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    if selected {
        (theme.background, theme.background.opacity(0.72))
    } else {
        (theme.foreground, theme.muted_foreground)
    }
}
fn list_style(button: Button, selected: bool, cx: &App) -> Button {
    let theme = cx.theme();
    let (fill, hover) = if selected {
        (theme.foreground, theme.foreground)
    } else {
        (theme.transparent, theme.accent)
    };
    painted(button, fill, row_inks(selected, cx).0, hover, cx)
}
/// A button in colours of its own. The library paints a custom colour as a faint tint of
/// itself, so the solid fill goes on the button directly.
fn painted(button: Button, fill: Hsla, ink: Hsla, hover: Hsla, cx: &App) -> Button {
    button
        .custom(
            gpui_component::button::ButtonCustomVariant::new(cx)
                .color(fill)
                .foreground(ink)
                .hover(hover)
                .active(hover),
        )
        .bg(fill)
}
/// Width of the list column every page leads with.
fn list_width(compact: bool) -> f32 {
    if compact { 300. } else { 388. }
}
/// The list column itself.
fn sidebar(compact: bool, cx: &App) -> Div {
    column()
        .w(px(list_width(compact)))
        .flex_shrink_0()
        .border_r_2()
        .border_color(rule(cx))
}
/// Room for a list row's text. A button sizes itself to what it holds, so text inside one
/// only truncates when it is given its width: the column, less its rule and `taken`.
fn row_text(compact: bool, taken: f32) -> f32 {
    list_width(compact) - 2. - taken
}
/// Width of [`line_counts`]. The code face advances 0.6 em, so its text can be measured here.
fn line_counts_width(lines: git::LineCount) -> f32 {
    let advance = 12. * 0.6;
    let width = |count: u32| (grouped_count(count as usize).len() + 1) as f32 * advance;
    (width(lines.0) + if lines.1 > 0 { 8. + width(lines.1) } else { 0. }).ceil()
}
const RECENT_BRANCHES: &str = "Recent branches";
const LOCAL_BRANCHES: &str = "Local branches";
const REMOTE_BRANCHES: &str = "Remote branches";

/// One line of the branch list. A branch is named by its group and its place in that group.
/// Every line is a row tall, so the list builds only the lines in view.
enum RefLine {
    Heading(SharedString),
    Branch { group: &'static str, remote: bool, index: usize },
    Worktree(usize),
    Stash(usize),
}

/// One line of a page's list: a hairline below it, inverted while it is the selected one.
fn list_row(selected: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let (ink, _) = row_inks(selected, cx);
    let hover = theme.accent;
    row()
        .min_h(px(ROW))
        .flex_shrink_0()
        .pr_3()
        .gap_2()
        .border_b_1()
        .border_color(theme.border)
        .text_color(ink)
        .when(selected, |line| line.bg(theme.foreground))
        .when(!selected, |line| line.hover(move |style| style.bg(hover)))
}
/// A button inside a list row. The row paints hover and selection, so the button stays clear.
fn clear_style(button: Button, selected: bool, cx: &App) -> Button {
    let clear = cx.theme().transparent;
    painted(button, clear, row_inks(selected, cx).0, clear, cx)
}
/// A stop on the track: filled once the commit has reached the remote, hollow while it is
/// still local.
fn stop(size: f32, filled: bool, color: Hsla) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .border_2()
        .border_color(color)
        .when(filled, |stop| stop.bg(color))
}
/// The name of whatever a detail pane is showing.
fn title(label: impl Into<SharedString>, narrow: bool) -> Div {
    let label = label.into();
    div()
        .min_w_0()
        .font_family(DISPLAY)
        .text_size(px(if narrow { 24. } else { 30. }))
        .line_height(px(if narrow { 28. } else { 34. }))
        .font_weight(FontWeight::SEMIBOLD)
        .child(readable(format!("heading-{label}"), label))
}
/// A named group of related actions in a detail pane. The names share one column.
fn action_group(label: &'static str, buttons: Div, cx: &App) -> Div {
    row()
        .items_start()
        .px_5()
        .py_2()
        .gap_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .w(px(88.))
                .flex_shrink_0()
                .pt(px(7.))
                .text_size(px(13.))
                .text_color(cx.theme().muted_foreground)
                .child(readable(format!("group-{label}"), label)),
        )
        .child(buttons.flex_1().min_w_0().flex_wrap().gap_2())
}
/// The frame around a set of choices where exactly one is on. The chosen one is inverted.
fn segmented(cx: &App) -> Div {
    row()
        .gap_0()
        .flex_shrink_0()
        .border_1()
        .border_color(cx.theme().input)
        .rounded(px(3.))
        .overflow_hidden()
}
/// A bordered button that opens a menu.
fn checkbox(checked: bool, selected: bool, cx: &App) -> Div {
    let (ink, _) = row_inks(selected, cx);
    let paper = if selected {
        cx.theme().foreground
    } else {
        cx.theme().background
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(16.))
        .rounded(px(2.))
        .border_1()
        .border_color(ink)
        .bg(if checked { ink } else { paper })
        .when(checked, |d| d.child(icons::glyph(icons::Glyph::Check, paper)))
}
/// Lines added and removed, in the two colours that mean only that.
fn line_counts(lines: git::LineCount, selected: bool, cx: &App) -> Div {
    let theme = cx.theme();
    // An inverted row has the other theme's background, so it takes the other theme's pair.
    let pair = usize::from(selected != theme.is_dark());
    let (added, removed) = (ADDED[pair], REMOVED[pair]);
    row()
        .gap_2()
        .flex_shrink_0()
        .font_family(theme.mono_font_family.clone())
        .text_size(px(12.))
        .child(
            div()
                .text_color(rgb(added))
                .child(format!("+{}", grouped_count(lines.0 as usize))),
        )
        .when(lines.1 > 0, |r| {
            r.child(
                div()
                    .text_color(rgb(removed))
                    .child(format!("\u{2212}{}", grouped_count(lines.1 as usize))),
            )
        })
}
/// The names of the two versions over a side-by-side diff.
fn side_labels(labels: [&'static str; 2], cx: &App) -> Div {
    row()
        .gap_0()
        .h(px(26.))
        .flex_shrink_0()
        .border_b_1()
        .border_color(cx.theme().border)
        .children(labels.into_iter().map(|label| {
            div()
                .w_1_2()
                .px_3()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(readable(format!("diff-side-{label}"), label))
        }))
}
/// The last part of a path: the folder's own name.
fn folder_name(path: &str) -> String {
    let path = Path::new(path);
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
/// Commits being dragged in History, newest first.
#[derive(Clone)]
pub(super) struct DraggedCommits {
    ids: Vec<String>,
    label: SharedString,
}

impl Render for DraggedCommits {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded(px(6.))
            .bg(cx.theme().foreground)
            .text_color(cx.theme().background)
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.label.clone())
    }
}

/// Where commits dropped onto another commit go.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Landing {
    Above,
    Into,
    Below,
}

/// One line of an action menu; `None` is a rule between groups.
type MenuEntry = Option<(SharedString, Rc<dyn Fn(&mut GitDesk, &mut Window, &mut Context<GitDesk>)>)>;

/// The entry that adds the commit before the oldest of `run` to History's selection, as a
/// click with Shift held does. `run` is newest first.
fn grow_entry(repo: &git::Snapshot, run: &[&git::Commit]) -> Option<MenuEntry> {
    let (newest, oldest) = (run.first()?, run.last()?);
    let [before] = oldest.parents.as_slice() else {
        return None;
    };
    repo.commits.iter().any(|commit| commit.id == *before).then(|| {
        let (from, to) = (newest.id.clone(), before.clone());
        entry("Also select previous commit", move |app, w, cx| app.select_run(&from, &to, w, cx))
    })
}

/// Entries that repeat `run`, given newest first, on each of the other local branches.
/// shortcut: one entry for every branch, so a repository with dozens of them needs a
/// branch picker here instead.
fn pick_entries(repo: &git::Snapshot, run: &[&git::Commit]) -> Vec<MenuEntry> {
    // A merge has no one change to repeat, and a branch is not left in the middle of an operation.
    if repo.operation.is_some() || run.iter().any(|commit| commit.parents.len() > 1) {
        return Vec::new();
    }
    let commits: Vec<_> = run.iter().rev().map(|commit| commit.id.clone()).collect();
    repo.local
        .iter()
        .filter(|branch| **branch != repo.branch)
        .map(|branch| {
            let (branch, commits) = (branch.clone(), commits.clone());
            entry(format!("Cherry-pick onto {branch}"), move |app, w, cx| {
                app.pick_onto(branch.clone(), commits.clone(), w, cx)
            })
        })
        .collect()
}

fn entry(
    label: impl Into<SharedString>,
    run: impl Fn(&mut GitDesk, &mut Window, &mut Context<GitDesk>) + 'static,
) -> MenuEntry {
    Some((label.into(), Rc::new(run)))
}

/// The entries as a right-click menu.
fn popup(mut menu: PopupMenu, view: &WeakEntity<GitDesk>, entries: Vec<MenuEntry>) -> PopupMenu {
    for entry in entries {
        menu = match entry {
            Some((label, run)) => {
                let view = view.clone();
                menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let _ = view.update(cx, |app, cx| run(app, window, cx));
                }))
            }
            None => menu.separator(),
        };
    }
    menu
}

/// Moves focus to the next or previous stop inside `scope`, wrapping at its ends.
pub fn step_focus(scope: &FocusHandle, back: bool, window: &mut Window, cx: &mut App) {
    let mut first = None;
    loop {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        let Some(focus) = window.focused(cx) else {
            break;
        };
        if scope.contains_focused(window, cx) || first.as_ref() == Some(&focus) {
            break;
        }
        first.get_or_insert(focus);
    }
}

/// Actions for one row of the changed files list, shared by its right-click menu and the
/// File actions button. `count` is how many selected rows the group actions cover.
fn file_menu(
    file: &git::FileChange,
    staged: bool,
    count: usize,
    editors: &[editors::Editor],
) -> Vec<MenuEntry> {
    let mut menu = Vec::new();
    let path = file.path.clone();
    if !file.has_conflict() {
        let label = match (staged, count) {
            (false, 1) => "Include in commit".to_owned(),
            (true, 1) => "Exclude from commit".to_owned(),
            (false, _) => format!("Include {count} selected files"),
            (true, _) => format!("Exclude {count} selected files"),
        };
        let target = file.clone();
        menu.push(entry(label, move |app, w, cx| {
            app.include(&target, staged, w, cx)
        }));
        let label = if count == 1 {
            "Discard changes…".to_owned()
        } else {
            format!("Discard {count} selected changes…")
        };
        let target = file.clone();
        menu.push(entry(label, move |app, w, cx| {
            app.discard_file(&target, staged, w, cx)
        }));
        menu.push(None);
    }
    if file.index == '?' {
        let mut patterns = vec![("Ignore file".to_owned(), git::ignore_pattern(&path))];
        if let Some(extension) = Path::new(&path).extension().and_then(|e| e.to_str()) {
            patterns.push((
                format!("Ignore all .{extension} files"),
                format!("*.{extension}"),
            ));
        }
        for (label, pattern) in patterns {
            menu.push(entry(label, move |app, w, cx| {
                let pattern = pattern.clone();
                app.mutate("Updating .gitignore…", w, cx, move |root| {
                    git::ignore(root, &pattern)
                })
            }));
        }
        menu.push(None);
    }
    for (label, absolute) in [("Copy file path", true), ("Copy relative path", false)] {
        let path = path.clone();
        menu.push(entry(label, move |app, _, cx| {
            let Some(root) = app.root() else {
                return;
            };
            let text = if absolute {
                root.join(&path)
            } else {
                PathBuf::from(&path)
            };
            cx.write_to_clipboard(ClipboardItem::new_string(native(&text)));
        }));
    }
    let blame_path = path.clone();
    menu.push(None);
    menu.push(entry("Show blame", move |app, w, cx| {
        let path = blame_path.clone();
        app.inspect(format!("Blame · {path}"), w, cx, move |root| {
            git::blame(root, &path).map(String::from)
        });
    }));
    let reveal = path.clone();
    menu.push(None);
    menu.push(entry("Show in file manager", move |app, w, cx| {
        app.reveal(Some(reveal.clone()), w, cx)
    }));
    if file.work_tree == 'D' || file.index == 'D' {
        return menu;
    }
    for editor in editors {
        let label = format!("Open in {}", editor.name);
        let (editor, path) = (editor.path.clone(), path.clone());
        menu.push(entry(label, move |app, w, cx| {
            if let Some(root) = app.root() {
                app.launch_editor(Some(editor.clone()), root.join(&path), w, cx);
            }
        }));
    }
    menu.push(entry("Open with default program", move |app, w, cx| {
        let path = path.clone();
        app.external("Opening file…", w, cx, move |root| {
            open_local(&root.join(path))
        });
    }));
    menu
}
/// The word, the letter and the colour of a change. Only new, deleted and conflicted files are
/// coloured, so the common case stays quiet.
fn file_status(change: char, cx: &App) -> (&'static str, &'static str, Hsla) {
    let theme = cx.theme();
    match change {
        'D' => ("Deleted", "D", theme.danger),
        '?' => ("New", "N", theme.success),
        'A' => ("Added", "A", theme.success),
        'M' => ("Modified", "M", theme.foreground),
        'T' => ("Type change", "T", theme.foreground),
        'R' => ("Renamed", "R", theme.foreground),
        'C' => ("Copied", "C", theme.foreground),
        'U' => ("Conflict", "U", theme.danger),
        _ => ("Changed", "M", theme.foreground),
    }
}
/// The boxed status letter every file list leads with. A conflict is the one filled box.
fn status_box(change: char, selected: bool, cx: &App) -> Div {
    let (_, letter, color) = file_status(change, cx);
    let (ink, _) = row_inks(selected, cx);
    let color = if selected { ink } else { color };
    let filled = change == 'U' && !selected;
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(18.))
        .rounded(px(2.))
        .border_1()
        .border_color(color)
        .when(filled, |d| d.bg(color))
        .text_color(if filled { cx.theme().background } else { color })
        .font_family(cx.theme().mono_font_family.clone())
        .font_weight(FontWeight::BOLD)
        .text_size(px(11.))
        .line_height(px(14.))
        .child(letter)
}
/// A file's bytes as a picture, when they begin as one of the kinds GitDesk draws.
pub(super) fn picture(bytes: Vec<u8>) -> Option<std::sync::Arc<Image>> {
    let format = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xff, 0xd8, ..] => ImageFormat::Jpeg,
        [b'G', b'I', b'F', b'8', ..] => ImageFormat::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::Webp,
        [b'B', b'M', ..] => ImageFormat::Bmp,
        _ => return None,
    };
    Some(std::sync::Arc::new(Image::from_bytes(format, bytes)))
}
/// The width and height of a picture, read from its header alone.
pub(super) fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    ::image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// Where two pictures differ, as a picture: black where they agree, brighter the more they
/// differ. They are laid over each other from the top left corner.
pub(super) fn difference(before: &[u8], after: &[u8]) -> Option<std::sync::Arc<Image>> {
    use ::image::{Rgba, RgbaImage};
    let [before, after] =
        [before, after].map(|bytes| ::image::load_from_memory(bytes).ok().map(|picture| picture.to_rgba8()));
    let (before, after) = (before?, after?);
    // Colour is weighed by how opaque it is, so a transparent pixel reads as no colour.
    let at = |picture: &RgbaImage, x: u32, y: u32| {
        let Some(&Rgba([r, g, b, a])) = picture.get_pixel_checked(x, y) else {
            return [0u16; 3];
        };
        [r, g, b].map(|channel| u16::from(channel) * u16::from(a) / 255)
    };
    let width = before.width().max(after.width());
    let height = before.height().max(after.height());
    let difference = RgbaImage::from_fn(width, height, |x, y| {
        let (old, new) = (at(&before, x, y), at(&after, x, y));
        let [r, g, b] = [0, 1, 2].map(|c| old[c].abs_diff(new[c]) as u8);
        Rgba([r, g, b, 255])
    });
    let mut bytes = Vec::new();
    difference.write_to(&mut std::io::Cursor::new(&mut bytes), ::image::ImageFormat::Png).ok()?;
    picture(bytes)
}

/// The ways to show a picture that changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageView {
    #[default]
    Sides,
    /// The new picture wiped over the old.
    Swipe,
    /// The new picture faded in over the old.
    Onion,
    Difference,
}

/// Background of a diff line and the colour of its sign.
fn diff_colors(prefix: char, cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    let background = match prefix {
        '+' => ADDED_ROW[usize::from(theme.is_dark())],
        '-' => REMOVED_ROW[usize::from(theme.is_dark())],
        _ => return (theme.background, theme.muted_foreground),
    };
    (
        rgb(background).into(),
        if prefix == '+' {
            theme.success
        } else {
            theme.danger
        },
    )
}

impl GitDesk {
    /// A button that opens a list of actions under it. The list is ordinary buttons, so the
    /// keyboard and screen readers reach every action: Enter opens it on the first one, the
    /// arrow keys move through it, and Escape or leaving it closes it.
    fn menu(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
        entries: impl FnOnce() -> Vec<MenuEntry>,
    ) -> Popover {
        let label: SharedString = label.into();
        let open = self.menu == Some(id) && !self.busy;
        let trigger = Button::new(id)
            .named(label.clone())
            .h(px(34.))
            .disabled(self.busy)
            .child(row().gap_2().child(label).child(icons::glyph(
                icons::Glyph::Chevron,
                cx.theme().muted_foreground,
            )))
            .on_click(cx.listener(move |app, event: &ClickEvent, window, cx| {
                // The click has just focused this button.
                app.menu_return = window.focused(cx);
                // A pointer press has already opened or closed the menu by the time it clicks.
                // Focus on the button would read as leaving the open menu and close it, so it
                // goes back to the list before a frame can report the move.
                if !event.is_keyboard() {
                    if app.menu == Some(id) {
                        app.menu_focus.focus(window, cx);
                    }
                    return;
                }
                if app.menu == Some(id) {
                    app.close_menu(window, cx);
                } else {
                    app.close_menu(window, cx);
                    app.menu = Some(id);
                    app.menu_focus.focus(window, cx);
                    cx.notify();
                }
            }));
        let scope = self.menu_focus.clone();
        let entries = if open { entries() } else { Vec::new() };
        // Where each entry that takes focus sits in the list, so that a long list scrolls to
        // the one the arrow keys reach.
        let stops: Vec<usize> = entries.iter().enumerate().filter(|(_, entry)| entry.is_some()).map(|(ix, _)| ix).collect();
        let scroll = self.menu_scroll.clone();
        let mut list = column()
            .id("menu-list")
            .track_focus(&self.menu_focus)
            .track_scroll(&self.menu_scroll)
            .max_h(px(360.))
            .overflow_y_scroll()
            .on_key_down(cx.listener(move |app, event: &KeyDownEvent, window, cx| {
                let back = match event.keystroke.key.as_str() {
                    "down" => false,
                    "up" => true,
                    _ => return,
                };
                step_focus(&scope, back, window, cx);
                // Focus wraps round the list, and so does this.
                let count = stops.len();
                if count > 0 {
                    let at = match (app.menu_at, back) {
                        (None, false) => 0,
                        (None, true) => count - 1,
                        (Some(at), false) => (at + 1) % count,
                        (Some(at), true) => (at + count - 1) % count,
                    };
                    app.menu_at = Some(at);
                    scroll.scroll_to_item(stops[at]);
                    // The scroll is applied when the list is next drawn.
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .min_w(px(220.))
            .p_1()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().input)
            .rounded(px(3.));
        for (ix, entry) in entries.into_iter().enumerate() {
            let Some((label, run)) = entry else {
                list = list.child(div().h(gpui::px(1.)).my_1().bg(cx.theme().border));
                continue;
            };
            list = list.child(
                self.action(format!("{id}-{ix}"), label, false, false, cx, move |app, w, cx| {
                    app.close_menu(w, cx);
                    run(app, w, cx);
                })
                .ghost()
                .justify_start()
                .w_full(),
            );
        }
        let view = cx.weak_entity();
        Popover::new(id)
            .appearance(false)
            // Opening hands focus to the list. Left to the popover, focus goes to a handle of
            // its own, which reads as focus leaving the menu and closes it again.
            .track_focus(&self.menu_focus)
            .open(open)
            .on_open_change(move |open, window, cx| {
                let _ = view.update(cx, |app, cx| {
                    if !*open {
                        app.close_menu(window, cx);
                    } else if !app.busy {
                        app.close_menu(window, cx);
                        app.menu = Some(id);
                        cx.notify();
                    }
                });
            })
            .trigger(trigger)
            .child(list)
    }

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
            .with_size(scaled(34., cx))
            .h(px(34.))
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
                    .font_weight(FontWeight::BOLD)
                    .child(label),
            )
        } else {
            button.label(label)
        };
        button.on_click(cx.listener(move |app, _, window, cx| action(app, window, cx)))
    }

    /// The button inside a list row. Its text is given `width`, so a long name ends in an
    /// ellipsis instead of running under the next column.
    fn row_action(
        &self,
        button_id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        width: f32,
        selected: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        let label = label.into();
        Button::new(button_id)
            .named(label.clone())
            .tooltip(label.clone())
            .option(selected)
            .map(|b| clear_style(b, selected, cx))
            .disabled(self.busy)
            .justify_start()
            .w_full()
            .h(px(ROW - 1.))
            .px_3()
            .rounded(px(0.))
            .child(div().w(px(width)).one_line().child(label))
            .on_click(cx.listener(move |app, _, window, cx| action(app, window, cx)))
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

    /// Marks Settings while a newer release is waiting there.
    fn page_label(&self, page: Page) -> &'static str {
        if page == Page::Settings && matches!(self.update, update::Status::Available(_)) {
            "Settings • Update"
        } else {
            page.label()
        }
    }

    /// The top of a page's list column: what it lists, a note on its state, and the filter.
    fn list_head(
        &self,
        title: String,
        note: String,
        filter: impl Into<SharedString>,
        cx: &App,
    ) -> Div {
        column()
            .flex_shrink_0()
            .p_3()
            .gap_2()
            .child(
                row()
                    .items_end()
                    .justify_between()
                    .child(heading(title))
                    .when(!note.is_empty(), |head| head.child(caption(note, cx))),
            )
            .child(
                Input::new(&self.filter, filter)
                    .h(px(34.))
                    .prefix(icons::search(cx.theme().muted_foreground)),
            )
    }

    /// The icon rail beside the work: every page as a drawn icon, ink in both themes. The
    /// open page is a teal square.
    fn rail(&self, cx: &mut Context<Self>) -> Div {
        let mut rail = column()
            .w(px(56.))
            .flex_shrink_0()
            .items_center()
            .pt_2()
            .gap_1()
            .bg(rgb(RAIL))
            .child(
                div()
                    .size(px(38.))
                    .mb_2()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(cx.theme().primary)
                    .child(icons::glyph(icons::Glyph::Check, cx.theme().primary_foreground)),
            );
        for (page, symbol) in [
            (Page::Repositories, "icons/folder.svg"),
            (Page::Changes, "icons/file-text.svg"),
            (Page::History, "icons/clock.svg"),
            (Page::Branches, "icons/git-branch.svg"),
            (Page::PullRequests, "icons/git-pull-request.svg"),
        ] {
            rail = rail.child(self.rail_button(page, symbol, cx));
        }
        rail.child(div().flex_1())
            .child(self.rail_button(Page::Settings, "icons/settings.svg", cx))
    }

    /// One page as a rail button. The name carries to screen readers and the tooltip.
    fn rail_button(&self, page: Page, symbol: &'static str, cx: &mut Context<Self>) -> Button {
        let active = self.page == page;
        let quiet = rgb(RAIL_QUIET).into();
        let ink = cx.theme().primary_foreground;
        // The open page stays teal under the pointer: its ink would vanish on the rail's hover.
        let hover = if active {
            cx.theme().primary_hover
        } else {
            rgb(RAIL_HOVER).into()
        };
        Button::new(format!("rail-{}", page.label()))
            .named(self.page_label(page))
            // Screen readers hear which page is open, as they did with the tab strip.
            .selection(active)
            .tooltip(self.page_label(page))
            .map(|b| {
                let fill = if active { cx.theme().primary } else { cx.theme().transparent };
                painted(b, fill, if active { ink } else { quiet }, hover, cx)
            })
            .disabled(self.busy)
            .h(px(38.))
            .w(px(38.))
            .p_0()
            .rounded(px(10.))
            .child(
                icons::rail_icon(symbol, if active { ink } else { quiet }, 18.),
            )
            .on_click(cx.listener(move |app, _, w, cx| app.navigate(page, w, cx)))
    }

    /// The top bar over the work: where the work comes from, the branch that carries it, and
    /// where it goes, then the sync tools at the right. Sits on the paper under a 2px rule.
    fn toolbar(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let mut bar = div()
            .flex()
            .items_center()
            .gap_1()
            .h(px(52.))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_b_2()
            .border_color(rule(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .px_4()
                    .font_family(DISPLAY)
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child("GitDesk"),
            );
        if self.wants_sign_in() {
            // The sign-in screen stands alone: the bar carries only the name.
            return bar;
        }
        let Some(repo) = &self.repo else {
            let next = if self.page == Page::Repositories {
                Page::Settings
            } else {
                Page::Repositories
            };
            return bar.child(div().flex_1()).child(
                Button::new(next.label())
                    .named(self.page_label(next))
                    .h(px(36.))
                    .px_4()
                    .rounded(px(18.))
                    .disabled(self.busy)
                    .label(self.page_label(next))
                    .on_click(cx.listener(move |app, _, w, cx| app.navigate(next, w, cx))),
            );
        };
        let name = repo
            .root
            .file_name()
            .unwrap_or(repo.root.as_os_str())
            .to_string_lossy()
            .into_owned();
        for (page, value) in [
            (Page::Repositories, name),
            (Page::Branches, repo.branch.clone()),
        ] {
            bar = bar.child(
                Button::new(format!("bar-{}", page.label()))
                    .named(format!("{}: {value}", page.label()))
                    .selection(self.page == page)
                    .when(self.page == page, |b| b.bg(cx.theme().muted))
                    .disabled(self.busy)
                    .h(px(36.))
                    .min_w(px(if compact { 96. } else { 120. }))
                    .max_w(px(280.))
                    .px_4()
                    .rounded(px(18.))
                    .justify_start()
                    .child(
                        div()
                            .min_w_0()
                            .one_line()
                            .font_family(DISPLAY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(value),
                    )
                    .on_click(cx.listener(move |app, _, w, cx| app.navigate(page, w, cx))),
            );
        }
        let has_remote =
            repo.origin.is_some() || !repo.upstream.is_empty() || !repo.remote.is_empty();
        bar = bar.child(div().flex_1());
        if !compact {
            let remote = if !repo.upstream.is_empty() {
                repo.upstream.clone()
            } else if has_remote {
                "Not published".to_owned()
            } else {
                "No remote".to_owned()
            };
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .max_w(px(300.))
                    .px_2()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .one_line()
                    .child(remote),
            );
        }
        let mut tools = row().gap_2().pr_2().flex_shrink_0();
        if has_remote {
            let (icon, label) = if repo.behind > 0 {
                (
                    icons::Glyph::Pull,
                    format!("Pull {}", plural(repo.behind as usize, "commit", "commits")),
                )
            } else if repo.ahead > 0 || !repo.unpushed_tags.is_empty() {
                (
                    icons::Glyph::Push,
                    if repo.ahead > 0 {
                        format!("Push {}", plural(repo.ahead as usize, "commit", "commits"))
                    } else {
                        format!("Push {}", plural(repo.unpushed_tags.len(), "tag", "tags"))
                    },
                )
            } else {
                (icons::Glyph::Fetch, "Fetch remote".to_owned())
            };
            // Commits waiting to move make this the teal button; an idle fetch stays quiet.
            let waiting = !matches!(icon, icons::Glyph::Fetch);
            tools = tools.child(
                Button::new("sync")
                    .named(label.clone())
                    // The border keeps the pill the size of its quiet, bordered state.
                    .when(waiting, |b| b.primary().border_1())
                    .disabled(self.busy)
                    .h(px(36.))
                    .rounded(px(18.))
                    .px_4()
                    .child(icons::glyph(
                        icon,
                        if waiting {
                            cx.theme().primary_foreground
                        } else {
                            cx.theme().foreground
                        },
                    ))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                    .on_click(cx.listener(move |app, _, w, cx| match icon {
                        icons::Glyph::Pull => app.pull(w, cx),
                        icons::Glyph::Push => app.push(w, cx),
                        _ => app.fetch(w, cx),
                    })),
            );
        }
        tools = tools.child(
            Button::new("repo-actions")
                .named("Repository actions")
                .disabled(self.busy)
                .h(px(36.))
                .px_3()
                .rounded(px(18.))
                .child(if compact {
                    "Actions"
                } else {
                    "Repository actions"
                })
                .child(icons::glyph(icons::Glyph::Chevron, cx.theme().muted_foreground))
                .on_click(cx.listener(|app, _, _, cx| {
                    app.show_repo_actions = !app.show_repo_actions;
                    cx.notify();
                })),
        );
        bar.child(tools)
    }

    fn repository_actions(&self, cx: &mut Context<Self>) -> Div {
        let mut menu = column()
            .absolute()
            .top(px(60.))
            .right(px(12.))
            .min_w(px(220.))
            .p_1()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().input)
            .rounded(px(3.))
            .occlude();
        let has_remote = self
            .repo
            .as_ref()
            .is_some_and(|r| r.origin.is_some() || !r.upstream.is_empty() || !r.remote.is_empty());
        let diverged = self
            .repo
            .as_ref()
            .is_some_and(|r| !r.upstream.is_empty() && r.ahead > 0 && r.behind > 0);
        for (id, label) in [
            ("fetch", "Fetch remote"),
            ("pull", "Pull commits"),
            ("push", "Push commits"),
            ("force-push", "Force push…"),
            ("refresh", "Refresh local changes"),
            ("undo-discard", "Restore last discarded changes…"),
            ("github", "View on GitHub"),
            ("editor", ""),
            ("terminal", "Open in terminal"),
            ("files", "Show in file manager"),
            ("open", "Open another folder"),
        ] {
            if id == "force-push" && !diverged {
                continue;
            }
            if id == "editor" {
                for (ix, editor) in self.editors.iter().enumerate() {
                    let path = editor.path.clone();
                    menu = menu.child(
                        self.action(
                            format!("editor-{ix}"),
                            format!("Open in {}", editor.name),
                            false,
                            false,
                            cx,
                            move |app, w, cx| {
                                app.show_repo_actions = false;
                                if let Some(root) = app.root() {
                                    app.launch_editor(Some(path.clone()), root, w, cx);
                                }
                                cx.notify();
                            },
                        )
                        .ghost()
                        .justify_start()
                        .w_full(),
                    );
                }
                continue;
            }
            let remote = matches!(id, "fetch" | "pull" | "push" | "github");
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
                            "fetch" => app.fetch(w, cx),
                            "pull" => app.pull(w, cx),
                            "push" => app.push(w, cx),
                            "force-push" => app.force_push(w, cx),
                            "refresh" => app.refresh(w, cx),
                            "undo-discard" => app.restore_discard(w, cx),
                            "github" => app.view_on_github("", cx),
                            "terminal" => app.open_terminal(w, cx),
                            "files" => app.reveal(None, w, cx),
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
        let field_label = |label: &'static str| {
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        };
        if matches!(form, Form::Clone) && self.page == Page::Repositories {
            let mut contents = column()
                .p_5()
                .gap_4()
                .child(
                    row()
                        .justify_between()
                        .child(heading("Clone repository"))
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
                    segmented(cx).children(
                        [
                            (CloneSource::GitHub, "GitHub"),
                            (CloneSource::Enterprise, "Enterprise"),
                            (CloneSource::Url, "URL"),
                        ]
                        .into_iter()
                        .map(|(source, label)| {
                            let on = self.clone_source == source;
                            self.action(
                                format!("clone-{label}"),
                                label,
                                false,
                                false,
                                cx,
                                move |app, w, cx| app.change_clone_source(source, w, cx),
                            )
                            .map(|b| list_style(b, on, cx))
                            .selection(on)
                            .rounded(px(0.))
                            .h(px(32.))
                            .flex_1()
                        }),
                    ),
                )
                .when(self.clone_source == CloneSource::Enterprise, |pane| {
                    pane.child(
                        row()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(
                                Input::new(&self.clone_host, "Enterprise host")
                                    .h(px(34.))
                                    .disabled(self.busy),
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
                            .gap_1()
                            .child(field_label("Repository URL"))
                            .child(
                                Input::new(&self.field, form.fields().0)
                                    .h(px(34.))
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
                        let on = selected.as_ref() == url;
                        list = list.child(
                            // The dialog is 520 wide: its border, padding and the button's own
                            // padding leave this much for a repository name.
                            list_row(on, cx).pr_0().child(self.row_action(
                                format!("clone-choice-{ix}"),
                                name.clone(),
                                520. - 4. - 40. - 24. - 12.,
                                on,
                                cx,
                                move |app, w, cx| {
                                    app.field.update(cx, |input, cx| {
                                        input.set_value(target.clone(), w, cx)
                                    });
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    pane.child(
                        Input::new(&self.clone_search, "Find a repository")
                            .h(px(34.))
                            .prefix(icons::search(cx.theme().muted_foreground)),
                    )
                    .child(
                        div()
                            .border_t_2()
                            .border_color(rule(cx))
                            .child(list.h(px((count as f32 * (ROW + 1.)).min(4. * (ROW + 1.))))),
                    )
                    .when(self.error, |pane| {
                        pane.child(
                            div()
                                .text_color(cx.theme().danger)
                                .child(readable("clone-error", self.status.clone())),
                        )
                    })
                })
                .child(
                    column()
                        .gap_1()
                        .child(field_label("Local path"))
                        .child(
                            Input::new(&self.field2, form.fields().1.unwrap_or("Local path"))
                                .h(px(34.))
                                .disabled(self.busy),
                        ),
                );
            contents = contents.child(
                row()
                    .justify_end()
                    .gap_2()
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

        // What a new repository starts with, under its name and folder.
        let starter = matches!(form, Form::NewRepository).then(|| {
            let toggle = |id: &'static str, label: &'static str, on: bool, flip: fn(&mut git::Starter)| {
                Button::new(id)
                    .named(label)
                    .checked(on)
                    .h(px(34.))
                    .disabled(self.busy)
                    .child(row().gap_2().child(checkbox(on, false, cx)).child(label))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        flip(&mut app.starter);
                        cx.notify();
                    }))
            };
            let readme = toggle("starter-readme", "Add a README", self.starter.readme, |starter| {
                starter.readme = !starter.readme
            });
            let commit = toggle("starter-commit", "Make the first commit", self.starter.commit, |starter| {
                starter.commit = !starter.commit
            });
            // GitHub's lists, or why they are not there yet.
            let (ignores, licenses, missing) = match &self.templates {
                Some(Ok((ignores, licenses))) => (&ignores[..], &licenses[..], None),
                Some(Err(_)) => (&[][..], &[][..], Some("unavailable")),
                None => (&[][..], &[][..], Some("loading…")),
            };
            let shown = |chosen: Option<&String>| {
                chosen.map_or_else(|| missing.unwrap_or("none").to_owned(), Clone::clone)
            };
            let ignore_label = format!(".gitignore: {}", shown(self.starter.ignore.as_ref()));
            let license_label = format!("License: {}", shown(self.starter.license.as_ref().map(|(_, name)| name)));
            row()
                .flex_wrap()
                .gap_2()
                .child(readme)
                .child(self.menu("starter-ignore", ignore_label, cx, || {
                    let none = entry("None", |app, _, cx| {
                        app.starter.ignore = None;
                        cx.notify();
                    });
                    let names = ignores.iter().map(|name| {
                        let chosen = name.clone();
                        entry(name.clone(), move |app, _, cx| {
                            app.starter.ignore = Some(chosen.clone());
                            cx.notify();
                        })
                    });
                    [none].into_iter().chain(names).collect()
                }))
                .child(self.menu("starter-license", license_label, cx, || {
                    let none = entry("None", |app, _, cx| {
                        app.starter.license = None;
                        cx.notify();
                    });
                    let names = licenses.iter().map(|license| {
                        let chosen = license.clone();
                        entry(license.1.clone(), move |app, _, cx| {
                            app.starter.license = Some(chosen.clone());
                            cx.notify();
                        })
                    });
                    [none].into_iter().chain(names).collect()
                }))
                .child(commit)
        });
        let (label, second) = form.fields();
        let mut form_row = row().items_end().gap_2().child(
            column()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(caption(label, cx))
                .child(
                    Input::new(&self.field, form.fields().0)
                        .h(px(34.))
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
                            .h(px(34.))
                            .disabled(self.busy),
                    ),
            );
        }
        Some(
            column()
                .flex_shrink_0()
                .px_5()
                .py_3()
                .gap_2()
                .bg(cx.theme().muted)
                .border_b_2()
                .border_color(rule(cx))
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
                )
                .children(starter),
        )
    }

    /// The first screen while no GitHub account is signed in.
    fn welcome(&self, cx: &mut Context<Self>) -> Div {
        // Until the saved sign-in has been looked up there is nothing to decide yet.
        let checking = matches!(self.account, Account::Checking);
        column().size_full().child(
            column()
                .w_full()
                .max_w(px(640.))
                .p_6()
                .gap_3()
                .child(title("Sign in to GitHub", false))
                .child(div().child(readable(
                    "sign-in-purpose",
                    "GitDesk uses your GitHub account to list pull requests, checks and your repositories, and to publish a repository.",
                )))
                .child(caption(
                    "Git keeps the sign-in in its credential manager, the one fetch, pull and push already use. GitDesk stores no password or token of its own.",
                    cx,
                ))
                .child(
                    row()
                        .flex_wrap()
                        .gap_2()
                        .pt_2()
                        .child(self.action(
                            "sign-in",
                            "Sign in with your browser",
                            true,
                            checking,
                            cx,
                            |app, w, cx| app.sign_in(w, cx),
                        ))
                        .child(self.action(
                            "sign-in-token",
                            "Use a token…",
                            false,
                            checking,
                            cx,
                            |app, w, cx| app.open_form(Form::Token, w, cx),
                        ))
                        .child(
                            self.action(
                                "sign-in-skip",
                                "Skip for now",
                                false,
                                false,
                                cx,
                                |app, _, cx| app.skip_sign_in(cx),
                            )
                            .ghost(),
                        ),
                )
                .child(caption(
                    "Local repositories and other Git hosts work without signing in. You can sign in later from Settings, under Accounts.",
                    cx,
                )),
        )
    }

    fn repositories(&self, cx: &mut Context<Self>) -> Div {
        let first_run = self.recent.is_empty();
        let actions = row()
            .flex_wrap()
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
        if first_run {
            return column().size_full().child(
                column()
                    .w_full()
                    .max_w(px(690.))
                    .p_6()
                    .gap_3()
                    .child(title("Open a repository", false))
                    .child(caption(
                        "Open a project from your computer, or clone one from GitHub to start reviewing changes.",
                        cx,
                    ))
                    .child(actions),
            );
        }
        let search = self.filter.read(cx).value().to_lowercase();
        let mut list = scroller("recent-repositories");
        let mut matches = 0;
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
            // The repository opened last leads the list, so resuming it is the next step.
            let resume = ix == 0 && search.is_empty();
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
                .tooltip(location.clone())
                .named(if label == "Open" {
                    format!("Open {name}")
                } else {
                    format!("{label} in {name}")
                });
            let listed = path.clone();
            let remove = self
                .action(
                    format!("forget-{ix}"),
                    "Remove",
                    false,
                    false,
                    cx,
                    move |app, _, cx| app.remove_recent(&listed, cx),
                )
                .ghost()
                .tooltip("Remove from this list. The folder stays on disk.")
                .named(format!("Remove {name} from the list"));
            list = list.child(
                row()
                    .min_h(px(52.))
                    .flex_shrink_0()
                    .px_5()
                    .gap_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .w(px(28.))
                            .flex_shrink_0()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_size(px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{:02}", ix + 1)),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(
                                row()
                                    .gap_2()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .one_line()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(name),
                                    )
                                    .when(current, |name| {
                                        name.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(12.))
                                                .text_color(cx.theme().muted_foreground)
                                                .child("Open now"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .one_line()
                                    .text_size(px(12.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(location),
                            ),
                    )
                    .when(!current, |item| item.child(remove))
                    .child(open),
            );
        }
        if matches == 0 {
            list = list.child(empty(
                "No matching repositories",
                "Try another name or folder path.",
                cx,
            ));
        }
        column()
            .size_full()
            .min_h_0()
            .child(
                row()
                    .flex_shrink_0()
                    .flex_wrap()
                    .items_end()
                    .px_5()
                    .pt_3()
                    .pb_3()
                    .gap_3()
                    .border_b_2()
                    .border_color(rule(cx))
                    .child(title(
                        plural(self.recent.len(), "repository", "repositories"),
                        false,
                    ))
                    .child(div().flex_1())
                    .when(self.recent.len() > 1 || !search.is_empty(), |head| {
                        head.child(
                            div().w(px(230.)).child(
                                Input::new(&self.filter, "Search repositories")
                                    .h(px(34.))
                                    .prefix(icons::search(cx.theme().muted_foreground)),
                            ),
                        )
                    })
                    .child(actions),
            )
            .child(list)
    }

    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            self.report(github::SIGNED_OUT, true, cx);
            return;
        };
        self.ask(
            "Publish this repository to GitHub?",
            "GitDesk will create a private repository on your account, named after this folder, and push the current branch.",
            "Publish privately",
            window,
            cx,
            move |app, w, cx| {
                app.mutate("Publishing private repository…", w, cx, move |path| {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or("This folder has no name to publish under.")?;
                    git::publish(path, &github::create_repository(&session, name)?)
                })
            },
        );
    }

    /// One line of the changed files list. Every row has the same columns: its number, the
    /// checkbox, the status letter, the path, then the lines added and removed.
    fn file_row(
        &self,
        files: &git::ChangedFiles,
        entry: git::FileRow,
        number: usize,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let git::FileRow { index, staged } = entry;
        let file = &files.entries[index];
        // With a group selected, the highlight marks the group; otherwise the open file.
        let is_selected = if self.selected.is_empty() {
            self.current_file
                .as_ref()
                .is_some_and(|(f, s)| *s == staged && f.path == file.path)
        } else {
            self.selected.contains(&(file.path.clone(), staged))
        };
        let (ink, quiet) = row_inks(is_selected, cx);
        let count = self.group_size(&file.path, staged);
        let conflict = file.has_conflict();
        let mixed = !conflict && file.has_staged() && file.has_work();
        let selection = file.clone();
        let target = file.clone();
        // The row paints hover and selection, so its buttons stay clear on either ground.
        let clear = || {
            gpui_component::button::ButtonCustomVariant::new(cx)
                .color(cx.theme().transparent)
                .foreground(ink)
                .hover(cx.theme().transparent)
                .active(cx.theme().transparent)
        };
        let stage = Button::new(format!("stage-{staged}-{}", file.path))
            .checked(staged)
            .custom(clear())
            .w(px(28.))
            .h(px(28.))
            .p_0()
            .tooltip(if count == 1 {
                format!("{} {}", if staged { "Unstage" } else { "Stage" }, file.path)
            } else {
                format!(
                    "{} {count} selected files",
                    if staged { "Unstage" } else { "Stage" }
                )
            })
            .disabled(self.busy || conflict)
            .child(checkbox(staged, is_selected, cx))
            .on_click(cx.listener(move |app, _, window, cx| {
                app.include(&target, staged, window, cx)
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
        let (status, _, _) = file_status(change, cx);
        let layer = if staged { "Staged" } else { "Unstaged" };
        const PART: f32 = 84.;
        let lines = files.lines(entry);
        // Every other column of the row is fixed, so the name takes what is left.
        let name_width = row_text(
            narrow,
            12. + 22. + 8. + 28. + 8. + 18. + 8. + GUTTER
                + if mixed { PART + 8. } else { 0. }
                + lines.map_or(0., |lines| line_counts_width(lines) + 8.),
        );
        let click = Button::new(format!("file-{staged}-{index}"))
            .tooltip(file.path.clone())
            .named(if mixed {
                format!("{}, {status}, {layer}", file.path)
            } else {
                format!("{}, {status}", file.path)
            })
            .option(is_selected)
            .disabled(self.busy)
            .custom(clear())
            .justify_start()
            .h(px(ROW - 1.))
            .px_0()
            .child(
                row()
                    .gap_0()
                    .w(px(name_width))
                    .when(!folder.is_empty(), |path| {
                        path.child(
                            div()
                                .min_w_0()
                                .one_line()
                                .text_color(quiet)
                                .child(folder.to_owned()),
                        )
                        .child(div().flex_shrink_0().text_color(quiet).child("/"))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            // A long name leaves its folder room for an ellipsis, so the slash
                            // never stands alone and reads as the root.
                            .max_w(px(name_width - if folder.is_empty() { 0. } else { 26. }))
                            .one_line()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(filename.to_owned()),
                    ),
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.click_file(selection.clone(), staged, window, cx)
            }));
        let view = cx.weak_entity();
        let target = file.clone();
        let editors = self.editors.clone();
        let content = row()
            .w_full()
            .h(px(ROW))
            .pl_3()
            .pr(px(GUTTER))
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_color(ink)
            .when(is_selected, |r| r.bg(cx.theme().foreground))
            .when(!is_selected, |r| {
                r.hover(|style| style.bg(cx.theme().accent))
            })
            .child(
                div()
                    .w(px(22.))
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(px(11.))
                    .text_color(quiet)
                    .child(format!("{number:02}")),
            )
            .child(stage)
            .child(status_box(change, is_selected, cx))
            .child(div().flex_1().min_w_0().overflow_hidden().child(click))
            .when(mixed, |r| {
                r.child(
                    div()
                        .w(px(PART))
                        .flex_shrink_0()
                        .text_right()
                        .text_size(px(12.))
                        .text_color(quiet)
                        .child(if staged {
                            "staged part"
                        } else {
                            "unstaged part"
                        }),
                )
            })
            .children(lines.map(|lines| line_counts(lines, is_selected, cx)));
        // The id keeps each row's menu state separate inside the virtual list.
        div()
            .id(("file-row", index * 2 + usize::from(staged)))
            .w_full()
            .child(content.context_menu(move |menu, _, _| {
                popup(menu, &view, file_menu(&target, staged, count, &editors))
            }))
    }

    fn changes(&self, repo: &git::Snapshot, window: &Window, cx: &mut Context<Self>) -> Div {
        let viewport = window.viewport_size();
        let staged_count = repo.files.staged_count;
        let count = repo.files.visible().len();
        let has_work = repo.files.entries.iter().any(|file| file.has_work());
        let all_staged = staged_count > 0 && !has_work;
        // Whole-list actions are off while a filter hides files they would still change.
        let blocked = repo.operation.is_some()
            || repo.files.conflict_count != 0
            || !self.filter.read(cx).value().is_empty();
        let stage_all = Button::new("stage-all")
            .checked(all_staged)
            .ghost()
            .w(px(28.))
            .h(px(28.))
            .p_0()
            .tooltip(if all_staged {
                "Unstage all files"
            } else {
                "Stage all files"
            })
            .disabled(self.busy || blocked || repo.files.entries.is_empty())
            .child(checkbox(all_staged, false, cx))
            .on_click(cx.listener(move |app, _, window, cx| {
                app.mutate(
                    if all_staged {
                        "Unstaging files…"
                    } else {
                        "Staging files…"
                    },
                    window,
                    cx,
                    move |root| {
                        if all_staged {
                            git::unstage(root, &[".".to_owned()])
                        } else {
                            git::git(root, &["add", "--all"])
                        }
                    },
                );
            }));
        let short = viewport.height < scaled(740., cx);
        let narrow = viewport.width < scaled(1080., cx);
        let expanded = self.more_commit;
        // The column heads sit over the same columns as every row beneath them.
        let heads = row()
            .h(px(30.))
            .flex_shrink_0()
            .pl_3()
            .pr(px(GUTTER))
            .gap_2()
            .border_b_1()
            .border_color(rule(cx))
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground)
            .child(div().w(px(22.)).flex_shrink_0().child("No."))
            .child(stage_all)
            .child(div().flex_1().min_w_0().child("File"))
            .when(repo.files.staged_lines.is_some(), |r| r.child("Lines"));
        let mut files = column()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(!repo.files.entries.is_empty(), |files| files.child(heads));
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
            let render = cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                let Some(repo) = app.repo.as_ref() else {
                    return Vec::new();
                };
                let first = range.start;
                repo.files
                    .visible()
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .enumerate()
                    .map(|(offset, &row)| app.file_row(&repo.files, row, first + offset + 1, narrow, cx))
                    .collect()
            });
            // The list is as tall as its rows, so the total sits right under the last one,
            // and it gives way first when the window is short.
            files = files.child(
                div()
                    .relative()
                    .h(px(count as f32 * ROW))
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        uniform_list("working-files", count, render)
                            .track_scroll(&self.file_scroll)
                            .size_full(),
                    )
                    .vertical_scrollbar(&self.file_scroll),
            );
        }
        // A short window keeps the rows; the list head already says how many are staged.
        if repo.operation.is_none() && !repo.files.entries.is_empty() && !short {
            files = files.child(
                row()
                    .h(px(38.))
                    .flex_shrink_0()
                    .pl_3()
                    .pr(px(GUTTER))
                    .justify_between()
                    .border_t_2()
                    .border_color(rule(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(readable(
                        "staged-total",
                        if staged_count == 0 {
                            "Nothing staged".to_owned()
                        } else {
                            format!("Staged · {}", plural(staged_count, "file", "files"))
                        },
                    ))
                    .children(
                        repo.files
                            .staged_lines
                            .filter(|_| staged_count > 0)
                            .map(|lines| line_counts(lines, false, cx)),
                    ),
            );
        }
        let summary_length = self.message.read(cx).value().chars().count();
        let mut commit = column()
            .p_3()
            .gap_2()
            .when(repo.operation.is_none(), |panel| {
                panel
                    .child(
                        row()
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.))
                                    .child(readable("commit-label", "Summary")),
                            )
                            .child(
                                div()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_size(px(12.))
                                    .text_color(if summary_length > SUMMARY_LENGTH {
                                        cx.theme().danger
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                                    .child(readable(
                                        "summary-length",
                                        format!("{summary_length} / {SUMMARY_LENGTH}"),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                Input::new(&self.message, "Commit summary")
                                    .h(px(36.))
                                    .disabled(self.busy)
                                    .context_menu(self.spelling_menu(false, cx)),
                            )
                            .child(self.underlines(false, cx)),
                    )
                    .when(expanded || !short, |panel| {
                        // A multi-line field takes Tab as an indent, which left no way out
                        // of this one by keyboard. A commit message has no use for the indent.
                        let menu = self.spelling_menu(true, cx);
                        panel.child(
                            div()
                                .relative()
                                .capture_action(|_: &IndentInline, window, cx| {
                                    window.focus_next(cx);
                                    cx.stop_propagation();
                                })
                                .capture_action(|_: &OutdentInline, window, cx| {
                                    window.focus_prev(cx);
                                    cx.stop_propagation();
                                })
                                .child(
                                    crate::accessibility::input(
                                        Textarea::new(&self.description)
                                            .bg(field_fill(self.busy, cx))
                                            .h(px(if expanded { 76. } else { 54. }))
                                            .disabled(self.busy)
                                            .context_menu(menu),
                                        self.description.clone(),
                                        "Description".into(),
                                        self.busy,
                                        cx,
                                    ),
                                )
                                .child(self.underlines(true, cx)),
                        )
                    })
                    .children(self.compose_help(cx))
                    .when(expanded, |panel| {
                        panel
                            .when(self.show_coauthor, |panel| {
                                panel.child(
                                    Input::new(&self.coauthor, "Co-author")
                                        .h(px(36.))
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
                                            app.coauthor.focus_handle(cx).focus(w, cx);
                                            cx.notify();
                                        },
                                    )
                                    .ghost()
                                    .justify_start()
                                    .px_0(),
                                )
                            })
                    })
            });
        if let Some(operation) = repo.operation {
            commit = commit
                .child(caption(format!("{operation} in progress"), cx))
                .child(self.operation_actions(operation, repo, cx));
        } else {
            let breaks = self.rule_breaks(cx);
            if let Some(check) = &self.rules {
                if check.found.guarded {
                    commit = commit.child(
                        rule_note(
                            "rule-guarded",
                            format!(
                                "{} is protected on GitHub, so a push straight to it may be refused. Commit to a new branch and open a pull request instead.",
                                repo.branch
                            ),
                            false,
                            cx,
                        )
                        .child(self.action("rule-branch", "New branch", false, false, cx, |app, w, cx| {
                            app.open_form(Form::NewBranch(None), w, cx)
                        })),
                    );
                }
                if check.found.signed && !check.signs {
                    commit = commit.child(rule_note(
                        "rule-signed",
                        format!("Commits to {} must be signed, and Git is not set to sign them.", repo.branch),
                        false,
                        cx,
                    ));
                }
            }
            for (ix, broken) in breaks.iter().enumerate() {
                commit = commit.child(rule_note(format!("rule-break-{ix}"), broken.clone(), true, cx));
            }
            commit = commit
                .child(
                    self.action(
                        "commit",
                        if staged_count == 0 {
                            format!("Commit to {}", repo.branch)
                        } else {
                            format!(
                                "Commit {} to {}",
                                plural(staged_count, "file", "files"),
                                repo.branch
                            )
                        },
                        true,
                        staged_count == 0
                            || self.message.read(cx).value().trim().is_empty()
                            || !breaks.is_empty(),
                        cx,
                        |app, w, cx| app.commit(false, w, cx),
                    )
                    .h(px(42.))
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
                            .child(self.action(
                                "save-stash",
                                "Stash changes",
                                false,
                                false,
                                cx,
                                |app, w, cx| {
                                    app.ask(
                                        "Save the working changes to a stash?",
                                        "Check the selected repository and branch before continuing.",
                                        "Continue",
                                        w,
                                        cx,
                                        |app, w, cx| {
                                            app.mutate("Running Git…", w, cx, |root| git::stash(root, None))
                                        },
                                    )
                                },
                            ))
                            .child(self.action(
                                "discard-all",
                                "Discard all…",
                                false,
                                !has_work || blocked,
                                cx,
                                |app, w, cx| app.discard_all(w, cx),
                            )),
                    )
                })
                .child(
                    row()
                        .flex_wrap()
                        .child(
                            self.action(
                                "commit-options",
                                if expanded {
                                    "Fewer options"
                                } else {
                                    "More options"
                                },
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
                            .h(px(24.)),
                        )
                        .when(self.claude_key, |options| {
                            options.child(
                                self.action(
                                    "write-message",
                                    "Write with Claude",
                                    false,
                                    staged_count == 0,
                                    cx,
                                    |app, w, cx| app.write_message(w, cx),
                                )
                                .ghost()
                                .small()
                                .h(px(24.)),
                            )
                        }),
                );
        }
        let pane = sidebar(narrow, cx)
            .child(self.list_head(
                if repo.operation.is_some() {
                    "Resolve conflicts".to_owned()
                } else {
                    plural(repo.files.entries.len(), "changed file", "changed files")
                },
                if repo.operation.is_some() {
                    format!("{} unresolved", repo.files.conflict_count)
                } else {
                    format!("{} staged", grouped_count(staged_count))
                },
                format!("Filter {}", self.page.label()),
                cx,
            ))
            .child(files)
            .child(
                column()
                    .id("commit-composer")
                    .flex_shrink_0()
                    .bg(cx.theme().muted)
                    .border_t_2()
                    .border_color(rule(cx))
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
                .child(self.change_details(repo, narrow, window, cx)),
        )
    }

    /// The bisect search as a strip on the History page: what is being asked of the user, then
    /// the answers. While the bad end has no good one yet, the list itself picks the good one.
    fn bisect_banner(&self, repo: &git::Snapshot, cx: &mut Context<Self>) -> Div {
        let abort = self.action(
            "bisect-abort",
            "Abort search",
            false,
            false,
            cx,
            |app, w, cx| app.bisect_abort(w, cx),
        );
        let strip = row()
            .flex_wrap()
            .px_5()
            .py_2()
            .gap_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted);
        if let Some(bad) = &self.bisect_bad {
            return strip
                .child(readable(
                    "bisect-picking",
                    format!(
                        "Bisecting: this walk starts at {}. Click the last commit that worked.",
                        repo.commits
                            .iter()
                            .find(|c| c.id == *bad)
                            .map(|c| c.subject.clone())
                            .unwrap_or_else(|| bad.chars().take(12).collect()),
                    ),
                ))
                .child(div().flex_1())
                .child(abort);
        }
        let tested = repo
            .commits
            .first()
            .map(|c| c.subject.clone())
            .unwrap_or_default();
        strip
            .child(div().font_weight(FontWeight::SEMIBOLD).child(readable(
                "bisect-testing",
                format!("Testing {tested}"),
            )))
            .child(caption("Does it work here?", cx))
            .child(div().flex_1())
            .children([
                self.action("bisect-good", "Works here", true, false, cx, |app, w, cx| {
                    app.bisect_mark(true, w, cx)
                }),
                self.action("bisect-bad", "Broken here", false, false, cx, |app, w, cx| {
                    app.bisect_mark(false, w, cx)
                }),
                abort,
            ])
    }

    fn operation_actions(
        &self,
        operation: &str,
        repo: &git::Snapshot,
        cx: &mut Context<Self>,
    ) -> Div {
        let command = operation.to_lowercase();
        let cont = command.clone();
        // A bisect has no --continue of its own: its steps are good, bad and reset.
        if operation == "Bisect" {
            return row().child(self.git_button(
                "abort",
                "End bisect",
                vec!["bisect".into(), "reset".into()],
                Some("End the bisect without a culprit and return to your branch?"),
                cx,
            ));
        }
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

    /// Where the open change is headed: the last commits on this branch, then the commit
    /// being staged. A filled stop has reached the remote.
    fn tracking_strip(&self, repo: &git::Snapshot, narrow: bool, cx: &App) -> Div {
        let theme = cx.theme();
        let ink = theme.foreground;
        let stop = |filled: bool, color: Hsla| {
            div()
                .size(px(10.))
                .flex_shrink_0()
                .rounded_full()
                .border_2()
                .border_color(color)
                .when(filled, |d| d.bg(color))
        };
        let mut strip = row()
            .h(px(38.))
            .flex_shrink_0()
            .px_5()
            .gap_2()
            .bg(theme.muted)
            .text_size(px(13.))
            .overflow_hidden();
        for commit in repo
            .commits
            .iter()
            .take(if narrow { 1 } else { 2 })
            .rev()
        {
            let local = repo.unpushed.contains(&commit.id);
            strip = strip
                .child(stop(!local, ink))
                .child(
                    div()
                        .flex_shrink_0()
                        .font_family(theme.mono_font_family.clone())
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.))
                        .child(commit.short.clone()),
                )
                .child(div().flex_1().min_w_0().one_line().child(if local {
                    format!("{} · not pushed", commit.subject)
                } else {
                    commit.subject.clone()
                }))
                .child(div().w(px(24.)).h(px(2.)).flex_shrink_0().bg(ink));
        }
        let staged = repo.files.staged_count;
        let next = if let Some(operation) = repo.operation {
            format!("{operation} in progress")
        } else if staged > 0 {
            format!("{} staged, not committed", plural(staged, "file", "files"))
        } else if repo.files.entries.is_empty() {
            "no changes".to_owned()
        } else {
            "nothing staged yet".to_owned()
        };
        strip
            .child(stop(false, theme.primary))
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::BOLD)
                    .child("Next"),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .child(readable("next-commit", next)),
            )
    }

    /// A transfer on its way. Until Git says how far along it is, a block travels the track
    /// at a steady pace; after that the fill eases to each new figure. With motion reduced,
    /// only a reported figure shows, and it does not ease.
    fn transfer_meter(&self, cx: &App) -> Option<Div> {
        let meter = self.meter.as_ref().filter(|_| self.busy)?;
        if meter.still && meter.fill.is_none() {
            return None;
        }
        let track = div()
            .flex_shrink_0()
            .relative()
            .overflow_hidden()
            .w(px(160.))
            .h(px(4.))
            .bg(cx.theme().border);
        let ink = div().h_full().bg(cx.theme().foreground);
        let Some((from, to, since)) = meter.fill else {
            const BLOCK: f32 = 0.3;
            let pass = Meter::TRAVEL.as_millis();
            let along = (meter.started.elapsed().as_millis() % pass) as f32 / pass as f32;
            let left = relative(along * (1. + BLOCK) - BLOCK);
            return Some(track.child(ink.absolute().top_0().left(left).w(relative(BLOCK))));
        };
        // Both ends come from the watcher, which is at most a moment behind the text beside
        // the meter; mixing in the newer figure would start an ease from behind the fill.
        let (from, to) = (f32::from(from) / 100., f32::from(to) / 100.);
        let along = if meter.still || from >= to {
            1.
        } else {
            (since.elapsed().as_secs_f32() / Meter::EASE.as_secs_f32()).min(1.)
        };
        // Fast at first, then settling: the figure is already true when the ease starts.
        let eased = 1. - (1. - along).powi(5);
        Some(track.child(ink.w(relative(from + (to - from) * eased))))
    }

    /// One of the three conflict panes: the current side, the incoming side or the working
    /// copy. Only the rows in view are built, so a long file costs no more than a short one.
    fn conflict_pane(&self, pane: usize, cx: &mut Context<Self>) -> Div {
        const BARS: [&str; 3] = ["conflict-current-bar", "conflict-incoming-bar", "conflict-working-bar"];
        let frame = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .font_family(cx.theme().mono_font_family.clone());
        let Some(lists) = &self.details.conflict_lists else {
            return frame;
        };
        let render = cx.processor(move |app, ix: usize, _, cx| {
            app.conflict_row(pane, ix, cx).w_full().into_any_element()
        });
        frame
            .child(list(lists[pane].clone(), render).size_full())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&lists[pane]).id(BARS[pane])),
            )
    }

    /// A line of a conflict pane. In the working copy, conflict regions sit on grey and their
    /// marker lines are bold, so what is still to resolve stands out from the code around it.
    fn conflict_row(&self, pane: usize, ix: usize, cx: &App) -> Div {
        let row = |line: &str| diff_row(format!(" {line}"), &[Some(ix as u32 + 1)], cx);
        if pane < 2 {
            let Some((ours, theirs)) = &self.details.conflict else {
                return div();
            };
            return row([ours, theirs][pane].lines().nth(ix).unwrap_or_default());
        }
        let mut inside = false;
        for (index, line) in self.details.working.text.lines().enumerate() {
            // Outside a conflict, a line of seven "=" is the file's own text.
            let marker = git::conflict_marker(line).filter(|mark| inside || *mark == '<');
            if index == ix {
                return if marker.is_some() {
                    row(line).bg(cx.theme().accent).font_weight(FontWeight::BOLD)
                } else if inside {
                    row(line).bg(cx.theme().muted)
                } else {
                    row(line)
                };
            }
            match marker {
                Some('<') => inside = true,
                Some('>') => inside = false,
                _ => {}
            }
        }
        div()
    }

    fn change_details(
        &self,
        repo: &git::Snapshot,
        narrow: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some((file, staged)) = &self.current_file else {
            if repo.files.entries.is_empty() {
                return column()
                    .flex_1()
                    .child(self.tracking_strip(repo, narrow, cx))
                    .child(
                        column()
                            .flex_1()
                            .justify_center()
                            .items_center()
                            .gap_3()
                            .p_6()
                            .child(
                                div()
                                    .size(px(44.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(12.))
                                    .bg(cx.theme().primary)
                                    .child(icons::glyph(
                                        icons::Glyph::Check,
                                        cx.theme().primary_foreground,
                                    )),
                            )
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
                            )),
                    );
            }
            return column()
                .flex_1()
                .child(self.tracking_strip(repo, narrow, cx))
                .child(empty(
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
        let lines = repo
            .files
            .entries
            .iter()
            .position(|entry| entry.path == file.path)
            .and_then(|index| repo.files.lines(git::FileRow { index, staged }));
        // gpui reports the width of text that can truncate differently from one layout pass to
        // the next, so a toolbar that wrapped on it was given the height of one row and drawn
        // on two. The path is measured here and its width is handed to the layout as given.
        let measure = |text: String| {
            let run = TextRun {
                len: text.len(),
                font: Font {
                    weight: FontWeight::SEMIBOLD,
                    ..font(DISPLAY)
                },
                color: cx.theme().foreground,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let size = scaled(if narrow { 24. } else { 30. }, cx);
            let line = window.text_system().shape_line(text.into(), size, &[run], None);
            line.width.ceil()
        };
        let folder_width = if folder.is_empty() {
            gpui::px(0.)
        } else {
            measure(format!("{folder}/"))
        };
        let title_width = folder_width + measure(filename.to_owned());
        let mut toolbar = row()
            .flex_wrap()
            .flex_shrink_0()
            .min_h(px(if narrow { 56. } else { 68. }))
            .px_5()
            .py_2()
            .gap_x_3()
            .gap_y_1()
            .child(
                row()
                    .gap_0()
                    .min_w_0()
                    .flex_basis(title_width)
                    .font_family(DISPLAY)
                    .text_size(px(if narrow { 24. } else { 30. }))
                    .line_height(px(if narrow { 28. } else { 34. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!folder.is_empty(), |path| {
                        path.child(
                            div()
                                .min_w_0()
                                .flex_basis(folder_width)
                                .one_line()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{folder}/")),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .one_line()
                            .child(readable("selected-filename", filename.to_owned())),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .flex_shrink_0()
                    .child(status_box(
                        if file.has_conflict() { 'U' } else { status },
                        false,
                        cx,
                    ))
                    .child(caption(
                        match (status, staged) {
                            _ if file.has_conflict() => "Conflict",
                            ('D', true) => "Staged deletion",
                            ('D', false) => "Deleted file",
                            ('A', true) => "Staged addition",
                            ('?', _) => "Untracked file",
                            (_, true) => "Staged changes",
                            _ => "Working tree changes",
                        },
                        cx,
                    ))
                    .children(lines.map(|lines| line_counts(lines, false, cx))),
            )
            .child(div().flex_1())
            .when(!one_sided && !file.has_conflict(), |bar| {
                bar.child(self.split_toggle(split, narrow, cx))
            })
            .when(!file.has_conflict(), |bar| {
                bar.child(
                    self.action(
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
                    )
                    .ghost(),
                )
            })
            .when(!one_sided && !file.has_conflict(), |bar| {
                let file = file.clone();
                bar.child(
                    self.action("whole-file", self.context_label(), false, false, cx, move |app, w, cx| {
                        app.whole_file = !app.whole_file;
                        app.select_file(file.clone(), staged, w, cx);
                    })
                    .ghost(),
                )
            })
            .child(self.menu("file-actions", "File actions", cx, || {
                let count = self.group_size(&file.path, staged);
                file_menu(&file, staged, count, &self.editors)
            }));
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
                    move |app, w, cx| app.mark_resolved(mark.clone(), w, cx),
                ))
                .child(self.action(
                    "reveal-conflict",
                    if self.editors.is_empty() {
                        "Open file"
                    } else {
                        "Open in editor"
                    },
                    false,
                    false,
                    cx,
                    move |app, w, cx| {
                        let path = path.clone();
                        if !app.editors.is_empty()
                            && let Some(root) = app.root()
                        {
                            app.launch_editor(None, root.join(&path), w, cx);
                            return;
                        }
                        app.external("Opening file…", w, cx, move |root| {
                            open_local(&root.join(path))
                        });
                    },
                ));
            if self.claude_key {
                let path = file.path.clone();
                toolbar = toolbar.child(self.action(
                    "suggest-resolution",
                    "Resolve with Claude",
                    false,
                    false,
                    cx,
                    move |app, w, cx| app.suggest_resolution(path.clone(), w, cx),
                ));
            }
        }
        if self.details.conflict.is_some() {
            let rebasing = self.repo.as_ref().and_then(|repo| repo.operation) == Some("Rebase");
            let sides = [
                (
                    "conflict-current",
                    if rebasing {
                        "Rebase target"
                    } else {
                        "Current branch"
                    },
                ),
                (
                    "conflict-incoming",
                    if rebasing {
                        "Replayed commit"
                    } else {
                        "Incoming changes"
                    },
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
                        .children(sides.into_iter().map(|(id, label)| {
                            column()
                        .w_1_2()
                        .min_w_0()
                        .min_h_0()
                        .border_r_1()
                        .border_color(cx.theme().border)
                        .child(
                            // The label sits on the strip's centre line beside a 26px button.
                            row().bg(cx.theme().muted).flex_wrap()
                                .justify_between()
                                .py_1()
                                .pr_2()
                                .child(section(label, cx).py_0())
                                .child({
                                    let incoming = id != "conflict-current";
                                    let path = file.path.clone();
                                    self.action(
                                        id,
                                        if incoming {
                                            "Use incoming side"
                                        } else {
                                            "Use this side"
                                        },
                                        false,
                                        false,
                                        cx,
                                        move |app, w, cx| {
                                            let path = path.clone();
                                            app.ask(
                                                if incoming {
                                                    "Replace the file with the incoming version?"
                                                } else {
                                                    "Replace the file with this side's version?"
                                                },
                                                "Edits you made to it are lost. If that side deleted the file, the file is removed.",
                                                "Replace",
                                                w,
                                                cx,
                                                move |app, w, cx| {
                                                    app.mutate("Resolving the file…", w, cx, move |root| {
                                                        git::take_side(root, &path, incoming)
                                                    })
                                                },
                                            );
                                        },
                                    )
                                    .small()
                                    .h(px(26.))
                                }),
                        )
                        .child(self.conflict_pane(usize::from(id != "conflict-current"), cx))
                        })),
                )
                .child(
                    column()
                        .h(relative(0.32))
                        .min_h(px(95.))
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(section(
                            match self.details.working.conflicts {
                                0 => "Working copy · no conflicts left".to_owned(),
                                1 => "Working copy · 1 conflict left".to_owned(),
                                n => format!("Working copy · {n} conflicts left"),
                            },
                            cx,
                        ))
                        .child(self.conflict_pane(2, cx))
                        .children(
                            if self.details.working.truncated {
                                Some("This is the start of the file. Open the file to see the rest.")
                            } else if self.details.working.text.is_empty() {
                                Some("The file is not in the working tree.")
                            } else {
                                None
                            }
                            .map(|note| caption(note, cx).px_3().pb_2()),
                        ),
                );
        }
        let labels = if staged {
            ["Last commit", "Staged version"]
        } else {
            ["Staged version", "Working copy"]
        };
        let header = side_labels(labels, cx);
        column()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(toolbar)
            .child(self.tracking_strip(repo, narrow, cx))
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(split, |panel| panel.child(header))
                    .child(self.patch_view(
                        "change-patch",
                        split,
                        !staged && file.index != '?' && !file.has_conflict() && !self.whitespace,
                        cx,
                    )),
            )
    }

    /// What the button that widens or narrows a diff says it will do.
    fn context_label(&self) -> &'static str {
        if self.whole_file {
            "Show changes only"
        } else {
            "Show whole file"
        }
    }

    /// The choice between one column of changes and the two versions side by side. A wide
    /// window and a narrow one each keep their own choice.
    fn split_toggle(&self, split: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let view = |label: &'static str, on: bool, cx: &mut Context<Self>| {
            self.action(
                label.to_lowercase(),
                label,
                false,
                false,
                cx,
                move |app, _, cx| {
                    if narrow {
                        app.compact_split = on;
                    } else {
                        app.split = on;
                    }
                    cx.notify();
                },
            )
            .map(|b| list_style(b, split == on, cx))
            .selection(split == on)
            .rounded(px(0.))
            .h(px(32.))
        };
        segmented(cx)
            .child(view("Unified", false, cx))
            .child(view("Split", true, cx))
    }

    /// The choice of how a changed picture is shown.
    fn image_toggle(&self, cx: &mut Context<Self>) -> Div {
        let view = |label: &'static str, view: ImageView, cx: &mut Context<Self>| {
            let on = self.image_view == view;
            self.action(format!("image-{label}"), label, false, false, cx, move |app, _, cx| {
                app.show_image_view(view, cx)
            })
            .map(|b| list_style(b, on, cx))
            .selection(on)
            .rounded(px(0.))
            .h(px(32.))
        };
        row().child(
            segmented(cx)
                .child(view("Side by side", ImageView::Sides, cx))
                .child(view("Swipe", ImageView::Swipe, cx))
                .child(view("Onion skin", ImageView::Onion, cx))
                .child(view("Difference", ImageView::Difference, cx)),
        )
    }

    /// Both versions of a changed picture in one frame: wiped, faded or compared.
    fn image_overlay(&self, cx: &mut Context<Self>) -> Div {
        let [Some(before), Some(after)] = self.details.images.clone() else {
            return div();
        };
        // The frame fits the larger picture, at most 640 by 420, and both are drawn to fit it.
        let (width, height) =
            self.details.sizes.iter().flatten().fold((1, 1), |(w, h), (x, y)| (w.max(*x), h.max(*y)));
        let scale = (420. / height as f32).min(640. / width as f32).min(1.);
        let (width, height) = (width as f32 * scale, height as f32 * scale);
        let frame = div()
            .relative()
            .w(px(width))
            .max_w_full()
            .h(px(height))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted);
        let drawn = |picture: std::sync::Arc<Image>| {
            img(picture).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Contain)
        };
        let share = match self.image_slider.read(cx).value().end() / 100. {
            share if share.is_finite() => share.clamp(0., 1.),
            _ => 0.5,
        };
        let slider = |label: &'static str, cx: &mut Context<Self>| {
            column()
                .gap_1()
                .w(px(width))
                .max_w_full()
                .child(Slider::new(&self.image_slider).horizontal().accessibility_label(label))
                .child(row().justify_between().child(caption("Before", cx)).child(caption("After", cx)))
        };
        match self.image_view {
            ImageView::Swipe => {
                // The new picture is drawn at the frame's size inside a share of it.
                let wiped = (share > 0.).then(|| {
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(relative(share))
                        .overflow_hidden()
                        .border_r_2()
                        .border_color(cx.theme().foreground)
                        .child(drawn(after).w(relative(1. / share)))
                });
                column()
                    .gap_2()
                    .child(frame.child(drawn(before)).children(wiped))
                    .child(slider("How much of the new picture is shown", cx))
            }
            ImageView::Onion => column()
                .gap_2()
                .child(frame.child(drawn(before)).child(drawn(after).opacity(share)))
                .child(slider("How strongly the new picture is shown", cx)),
            _ => {
                let shown = match &self.details.difference {
                    Some(difference) => frame.child(drawn(difference.clone())),
                    None => frame.child(div().p_3().child(caption("Comparing the pictures…", cx))),
                };
                column()
                    .gap_2()
                    .child(caption("Black where the pictures agree; the brighter, the more they differ.", cx))
                    .child(shown)
            }
        }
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
            pane = pane.font_family(cx.theme().font_family.clone()).p_5();
            let [before, after] = &self.details.images;
            if before.is_some() || after.is_some() {
                let both = before.is_some() && after.is_some();
                let toggle = both.then(|| self.image_toggle(cx));
                let side = |label: &str, picture: &Option<std::sync::Arc<Image>>| {
                    let picture = picture.clone()?;
                    let size = plural(picture.bytes.len(), "byte", "bytes");
                    let missing =
                        || div().child("This picture could not be drawn.").into_any_element();
                    Some(
                        column()
                            .flex_1()
                            .min_w(px(220.))
                            .gap_2()
                            .child(caption(format!("{label} \u{b7} {size}"), cx))
                            .child(
                                div()
                                    .flex()
                                    .justify_center()
                                    .p_3()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().muted)
                                    .child(
                                        img(picture)
                                            .max_w_full()
                                            .max_h(px(420.))
                                            .with_fallback(missing),
                                    ),
                            ),
                    )
                };
                if !both || self.image_view == ImageView::Sides {
                    return pane.overflow_y_scroll().gap_3().children(toggle).child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_start()
                            .gap_4()
                            .children(side(if both { "Before" } else { "Deleted" }, before))
                            .children(side(if both { "After" } else { "Added" }, after)),
                    );
                }
                return pane.overflow_y_scroll().gap_3().children(toggle).child(self.image_overlay(cx));
            }
            return pane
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
                .advance(font_id, scaled(CODE_SIZE, cx), '0')
                .map(|s| s.width)
                .unwrap_or(scaled(9., cx));
            let single_gutter = key == "change-patch"
                && self.current_file.as_ref().is_some_and(|(f, staged)| {
                    matches!(if *staged { f.index } else { f.work_tree }, 'A' | 'D' | '?')
                });
            let gutters = if split || single_gutter { 1. } else { 2. };
            let side_width = advance * index.longest_columns as f32
                + scaled(32. + 51. * gutters + if stage { 24. } else { 0. }, cx);
            let width = if split { gpui::px(0.) } else { side_width };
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
                .min_h(px(32.))
                .px_3()
                .border_t_2()
                .border_color(rule(cx))
                .font_family(cx.theme().font_family.clone())
                .child(
                    div()
                        .flex_1()
                        .one_line()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(line_text(first).to_owned()),
                )
                .when(can_stage, |r| {
                    let discarded = source.clone();
                    r.child(
                        self.action(
                            format!("discard-hunk-{h}"),
                            "Discard hunk",
                            false,
                            false,
                            cx,
                            move |app, w, cx| app.discard_selection(&discarded, h, None, w, cx),
                        )
                        .ghost()
                        .small()
                        .h(px(24.)),
                    )
                    .child(
                        self.action(
                            format!("hunk-{h}"),
                            "Stage hunk",
                            false,
                            false,
                            cx,
                            move |app, w, cx| app.stage_selection(&source, h, None, w, cx),
                        )
                        .small()
                        .h(px(24.)),
                    )
                });
        }
        // `side` is the old file or the new one; unless given, a removed line is the old file's.
        let cell = |i: usize, other: Option<usize>, gutters: &[Option<u32>], side: Option<usize>| {
            let line = line_text(i);
            let side = side.unwrap_or(usize::from(!line.starts_with('-')));
            let content = diff_row_pair(
                line.to_owned(),
                gutters,
                other.filter(|other| *other != i).map(line_text),
                index.lines[i].language,
                index.lines[i].open[side],
                cx,
            );
            if !can_stage {
                return content;
            }
            if !line.starts_with(['+', '-']) {
                return row()
                    .gap_0()
                    .child(div().w(px(24.)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().child(content));
            }
            let offset = i - hunk.start - 1;
            let source = source.clone();
            let discarded = source.clone();
            let view = cx.weak_entity();
            let line_row = row()
                .gap_0()
                .bg(diff_colors(line.chars().next().unwrap(), cx).0)
                .child(
                    Button::new(format!("line-{}-{h}-{offset}", self.details.title))
                        .ghost()
                        .p_0()
                        .w(px(24.))
                        .h(px(CODE_ROW))
                        .disabled(self.busy)
                        .tooltip(if line.starts_with('-') {
                            format!(
                                "Stage removed line {}",
                                index.lines[i].old.unwrap_or_default()
                            )
                        } else {
                            format!(
                                "Stage added line {}",
                                index.lines[i].new.unwrap_or_default()
                            )
                        })
                        .child(
                            div()
                                .size(px(12.))
                                .border_1()
                                .border_color(cx.theme().foreground)
                                .bg(cx.theme().background)
                                .rounded(px(2.)),
                        )
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.stage_selection(&source, h, Some(offset), w, cx)
                        })),
                )
                .child(div().flex_1().min_w_0().child(content));
            // A right-click undoes just this line in the file, as GitHub Desktop's does.
            div().child(
                div()
                    .id(SharedString::from(format!("line-menu-{h}-{offset}")))
                    .child(line_row)
                    .context_menu(move |menu, _, _| {
                        let discarded = discarded.clone();
                        popup(
                            menu,
                            &view,
                            vec![entry("Discard this line", move |app, w, cx| {
                                app.discard_selection(&discarded, h, Some(offset), w, cx)
                            })],
                        )
                    }),
            )
        };
        if !split {
            if let Some((file, staged)) = &self.current_file {
                match if *staged { file.index } else { file.work_tree } {
                    'D' => return cell(first, None, &[line.old], None),
                    'A' | '?' => return cell(first, None, &[line.new], None),
                    _ => {}
                }
            }
            return cell(first, None, &[line.old, line.new], None);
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
                    Some(side),
                ));
            }
            r = r.child(half);
        }
        r
    }

    /// The patch for a hunk or one of its lines, if the diff on screen is still the one clicked.
    fn selection_patch(
        &mut self,
        source: &std::rc::Rc<str>,
        h: usize,
        offset: Option<usize>,
        discard: bool,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let (file, false) = self.current_file.as_ref()? else {
            return None;
        };
        if !std::rc::Rc::ptr_eq(source, &self.details.text)
            || self.busy
            || file.path != self.details.title
            || self.whitespace
        {
            return None;
        }
        let patch = self
            .details
            .patch
            .stage_patch(&self.details.text, h, offset, discard);
        if patch.is_none() {
            self.report(
                "This selection needs more patch context. Use the whole file instead.",
                true,
                cx,
            );
        }
        patch
    }

    fn stage_selection(
        &mut self,
        source: &std::rc::Rc<str>,
        h: usize,
        offset: Option<usize>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(patch) = self.selection_patch(source, h, offset, false, cx) {
            self.mutate("Staging changes…", w, cx, move |root| {
                git::stage_patch(root, &patch)
            });
        }
    }

    /// Asks, then undoes a hunk or one line of it in the file on disk.
    fn discard_selection(
        &mut self,
        source: &std::rc::Rc<str>,
        h: usize,
        offset: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(patch) = self.selection_patch(source, h, offset, true, cx) {
            let (question, detail) = match offset {
                None => ("Discard this hunk?", "These unstaged lines will be permanently removed from the file."),
                Some(_) => ("Discard this line?", "This unstaged change will be permanently undone in the file."),
            };
            self.ask(question, detail, "Discard", w, cx, move |app, w, cx| {
                app.mutate("Discarding…", w, cx, move |root| git::discard_patch(root, &patch))
            });
        }
    }

    /// Shows on Branches what a pull request from the current branch would bring into the
    /// default branch, with a button that opens GitHub's form for it.
    pub(super) fn create_pull_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = &self.repo else {
            return;
        };
        if self.busy {
            return;
        }
        let (root, branch) = (repo.root.clone(), repo.branch.clone());
        self.navigate(Page::Branches, window, cx);
        self.job(
            "Loading pull request preview…",
            window,
            cx,
            move || git::pull_request_preview(&root),
            move |app, (base, commits, preview), _, cx| {
                app.branch_selection = None;
                app.stash_selection = None;
                app.worktree_selection = None;
                app.details = Details::new(format!("Pull request from {branch}"), preview);
                app.details.pull_request = Some((base, commits));
                app.report("Ready", false, cx);
            },
        );
    }

    /// Opens GitHub's form for a pull request from the current branch into `base`.
    fn open_pull_request_form(&mut self, base: &str, cx: &mut Context<Self>) {
        let branch = self.repo.as_ref().map(|repo| repo.branch.clone()).unwrap_or_default();
        let base = base.strip_prefix("origin/").unwrap_or(base);
        self.view_on_github(
            &format!("/compare/{}...{}?expand=1", github::encoded(base), github::encoded(&branch)),
            cx,
        );
    }

    /// Opens a page of this repository on github.com: `path` is added to its address.
    pub(super) fn view_on_github(&mut self, path: &str, cx: &mut Context<Self>) {
        match self.github_slug() {
            Some(slug) => {
                cx.open_url(&github::page(&slug, path));
                self.report("Opened GitHub in your browser.", false, cx);
            }
            None => self.report(
                "The origin remote of this repository is not on github.com.",
                true,
                cx,
            ),
        }
    }

    /// Shows a repository file in the file manager, or the repository folder itself.
    pub(super) fn reveal(
        &mut self,
        file: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.external("Opening file manager…", window, cx, move |root| {
            match file.map(|file| root.join(file)) {
                Some(path) if path.exists() => reveal_local(&path),
                Some(path) => open_local(path.parent().unwrap_or(root)),
                None => open_local(root),
            }
        });
    }

    pub(super) fn open_terminal(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.external("Opening terminal…", window, cx, open_terminal);
    }

    /// History is the tracking record: one stop per commit on a single track. A filled stop
    /// has reached the remote; a hollow one is still local.
    /// One commit in History's list. Only the rows in view are built.
    fn commit_row(&self, repo: &git::Snapshot, ix: usize, compact: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        const STOP: f32 = 52.;
        let commit = &repo.commits[ix];
        let last = repo.commits.len().saturating_sub(1);
        let entry = commit.clone();
        let active = self.history_id.as_ref() == Some(&commit.id)
            || self.history_run.contains(&commit.id);
        let local = repo.unpushed.contains(&commit.id);
        let (ink, quiet) = row_inks(active, cx);
        let paper = if active {
            cx.theme().foreground
        } else {
            cx.theme().background
        };
        // The track runs through the row; it starts at the newest stop and ends at the oldest.
        let track = div()
            .relative()
            .w(px(22.))
            .h(px(STOP))
            .flex_shrink_0()
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .w(px(2.))
                    .top(px(if ix == 0 { STOP / 2. } else { 0. }))
                    .bottom(px(if ix == last { STOP / 2. } else { 0. }))
                    .bg(ink),
            )
            .child(
                div()
                    .absolute()
                    .left(px(5.))
                    .top(px(STOP / 2. - 6.))
                    .size(px(12.))
                    .rounded_full()
                    .border_2()
                    .border_color(ink)
                    .bg(if local { paper } else { ink }),
            );
        // A commit in the selection drags the whole selection with it.
        let dragged = if self.history_run.len() > 1 && self.history_run.contains(&commit.id) {
            DraggedCommits {
                ids: self.history_run.clone(),
                label: plural(self.history_run.len(), "commit", "commits").into(),
            }
        } else {
            DraggedCommits { ids: vec![commit.id.clone()], label: commit.subject.clone().into() }
        };
        let zones = cx.has_active_drag().then(|| {
            let zone = |name: &str, landing: Landing| {
                let target = commit.id.clone();
                div()
                    .id(SharedString::from(format!("drop-{name}-{ix}")))
                    .w_full()
                    .on_drop(cx.listener(move |app, dragged: &DraggedCommits, w, cx| {
                        app.drop_commits(&dragged.ids, &target, landing, w, cx)
                    }))
            };
            let edge = cx.theme().foreground;
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .child(zone("above", Landing::Above).h(px(STOP / 4.)).drag_over::<DraggedCommits>(move |style, _, _, _| {
                    style.border_t_4().border_color(edge)
                }))
                .child(zone("into", Landing::Into).flex_1().drag_over::<DraggedCommits>(move |style, _, _, _| {
                    style.border_2().border_color(edge)
                }))
                .child(zone("below", Landing::Below).h(px(STOP / 4.)).drag_over::<DraggedCommits>(move |style, _, _, _| {
                    style.border_b_4().border_color(edge)
                }))
        });
        let button =
            Button::new(format!("commit-{ix}"))
                .tooltip(commit.subject.clone())
                .named(if local {
                    format!("{}, not pushed", commit.subject)
                } else {
                    commit.subject.clone()
                })
                .option(active)
                .map(|b| list_style(b, active, cx))
                .disabled(self.busy)
                .justify_start()
                .w_full()
                .h(px(STOP))
                .pl_3()
                .pr(px(GUTTER))
                .rounded(px(0.))
                .child(
                    row()
                        .w(px(row_text(compact, 12. + GUTTER)))
                        .gap_3()
                        .child(track)
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .one_line()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(commit.subject.clone()),
                                )
                                .child(
                                    row()
                                        .gap_2()
                                        .text_size(px(12.))
                                        .text_color(quiet)
                                        .children(self.avatars.get(&commit.id).map(|face| {
                                            img(face.clone()).size(px(16.)).rounded_full().flex_shrink_0()
                                        }))
                                        .child(div().flex_1().min_w_0().one_line().child(
                                            if local {
                                                format!(
                                                    "{} · {} · not pushed",
                                                    commit.author, commit.date
                                                )
                                            } else {
                                                format!("{} · {}", commit.author, commit.date)
                                            },
                                        ))
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .font_family(
                                                    cx.theme().mono_font_family.clone(),
                                                )
                                                .child(commit.short.clone()),
                                        ),
                                ),
                        ),
                )
                .on_click(cx.listener(move |app, click: &ClickEvent, w, cx| {
                    // With Shift, every commit from the selected one to this one is taken;
                    // with Ctrl, this one is added to the selection or taken out of it.
                    let from = app.history_id.clone().filter(|_| click.modifiers().shift);
                    if app.bisect_bad.is_none() && click.modifiers().secondary(cx) {
                        app.toggle_commit(&entry.id, w, cx);
                        return;
                    }
                    match from.filter(|_| app.bisect_bad.is_none()) {
                        Some(from) => app.select_run(&from, &entry.id, w, cx),
                        None => app.select_commit(&entry, w, cx),
                    }
                }));
        div()
            .id(SharedString::from(format!("commit-drag-{ix}")))
            .relative()
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .child(button)
            .children(zones)
    }

    fn history(&self, repo: &git::Snapshot, compact: bool, cx: &mut Context<Self>) -> Div {
        let query = self.filter.read(cx).value().to_lowercase();
        let shown: Vec<usize> = repo
            .commits
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                [&c.subject, &c.author, &c.short]
                    .iter()
                    .any(|value| value.to_lowercase().contains(&query))
            })
            .map(|(ix, _)| ix)
            .collect();
        let matches = shown.len();
        let list = if matches == 0 {
            section(
                if repo.commits.is_empty() {
                    "No commits yet"
                } else {
                    "No matching commits"
                },
                cx,
            )
            .into_any_element()
        } else {
            // Only the rows in view are built, so a long history costs no more than a short one.
            let render = cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
                let Some(repo) = app.repo.as_ref() else {
                    return Vec::new();
                };
                shown
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .map(|&ix| app.commit_row(repo, ix, compact, cx))
                    .collect()
            });
            uniform_list("history-list", matches, render)
                .track_scroll(&self.commit_scroll)
                .size_full()
                .into_any_element()
        };
        let sidebar = sidebar(compact, cx)
            .child(
                self.list_head(
                    if repo.commits.len() == 200 {
                        "Latest 200 commits".to_owned()
                    } else {
                        plural(repo.commits.len(), "commit", "commits")
                    },
                    // The status bar already says when there is no upstream.
                    if repo.upstream.is_empty() {
                        String::new()
                    } else if repo.unpushed.is_empty() {
                        "All pushed".to_owned()
                    } else {
                        format!("{} not pushed", repo.unpushed.len())
                    },
                    "Filter commits",
                    cx,
                )
                .border_b_1()
                .border_color(rule(cx)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(list)
                    .vertical_scrollbar(&self.commit_scroll)
                    // Over the list's foot, so that no row moves under the pointer.
                    .children(cx.has_active_drag().then(|| {
                let branches = repo.local.iter().filter(|branch| **branch != repo.branch);
                row()
                    .flex_wrap()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .px_3()
                    .py_2()
                    .bg(cx.theme().background)
                    .border_t_1()
                    .border_color(rule(cx))
                    .child(caption("Cherry-pick onto", cx))
                    .children(branches.take(8).enumerate().map(|(ix, branch)| {
                        let edge = cx.theme().foreground;
                        let name = branch.clone();
                        div()
                            .id(SharedString::from(format!("drop-branch-{ix}")))
                            .px_2()
                            .py_1()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_size(px(13.))
                            .drag_over::<DraggedCommits>(move |style, _, _, _| style.border_2().border_color(edge))
                            .on_drop(cx.listener(move |app, dragged: &DraggedCommits, w, cx| {
                                let oldest_first = dragged.ids.iter().rev().cloned().collect();
                                app.pick_onto(name.clone(), oldest_first, w, cx)
                            }))
                            .child(branch.clone())
                    }))
            })),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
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
                        .ghost(),
                    ),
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
                        .map(|b| {
                            list_style(b, app.details.commit_file.as_ref() == Some(path), cx)
                        })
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
                .track_scroll(&self.history_scroll)
                .size_full(),
            )
            .vertical_scrollbar(&self.history_scroll);
        // The commits selected together, while every one of them is still in the list.
        let run: Option<Vec<_>> = self
            .history_run
            .iter()
            .map(|id| repo.commits.iter().find(|commit| commit.id == *id))
            .collect();
        let run = run.filter(|run| run.len() > 1);
        // Whether the selection is a run, shown as one change, or commits apart from each other.
        let in_row = run.as_ref().is_some_and(|run| {
            repo.run(&run[0].id, &run[run.len() - 1].id).as_ref() == Some(&self.history_run)
        });
        let mut actions = row().gap_2();
        if let Some(run) = &run {
            actions = actions.child(self.menu("commit-actions", "Commit actions", cx, || {
                let ids = self.history_run.clone();
                let count = ids.len();
                let copy = ids.join("\n");
                let mut menu = vec![entry("Copy commit SHAs", move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                })];
                // Offered only when every one of them is still this branch's own to rewrite.
                let (oldest, newer) = ids.split_last().expect("a selection of several");
                if let Some(plan) = repo.squash_into(oldest, newer) {
                    menu.push(entry(format!("Squash {count} commits into one"), move |app, w, cx| {
                        let plan = plan.clone();
                        app.ask(
                            &format!("Combine these {count} commits into one?"),
                            "This rewrites commits that are not pushed yet. Uncommitted work is kept.",
                            "Continue",
                            w,
                            cx,
                            move |app, w, cx| {
                                app.undoable("squash");
                                app.mutate("Rewriting commits…", w, cx, move |root| {
                                    git::apply_rewrite(root, &plan)
                                })
                            },
                        )
                    }));
                }
                if in_row {
                    menu.extend(grow_entry(repo, run));
                }
                menu.extend(pick_entries(repo, run));
                menu
            }));
        } else if let Some(sha) = &self.history_id {
            let can_undo = repo
                .commits
                .first()
                .is_some_and(|c| c.id == *sha && !c.parents.is_empty())
                && (repo.upstream.is_empty() || repo.ahead > 0);
            let bisecting = repo.operation == Some("Bisect");
            actions = actions.child(self.menu("commit-actions", "Commit actions", cx, || {
                let (copy, tag, branch, github) = (sha.clone(), sha.clone(), sha.clone(), sha.clone());
                let mut menu = vec![
                    entry("Copy commit SHA", move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                    }),
                    entry("Create tag", move |app, w, cx| {
                        app.open_form(Form::NewTag(tag.clone()), w, cx)
                    }),
                    entry("Create branch from commit", move |app, w, cx| {
                        app.open_form(Form::NewBranch(Some(branch.clone())), w, cx)
                    }),
                    entry("View on GitHub", move |app, _, cx| {
                        app.view_on_github(&format!("/commit/{github}"), cx)
                    }),
                ];
                if !bisecting {
                    let bisect = sha.clone();
                    menu.push(entry("Find what broke (bisect)…", move |app, w, cx| {
                        app.bisect_start(
                            bisect.clone(),
                            w,
                            cx,
                        )
                    }));
                }
                for (label, args, prompt) in [
                    ("Checkout commit", words(&["switch", "--detach", sha]), "Check out this commit in detached HEAD?"),
                    ("Cherry-pick", words(&["cherry-pick", sha]), "Apply this commit to the current branch?"),
                    ("Revert commit", words(&["revert", "--no-edit", sha]), "Create a new commit that reverts this commit?"),
                    ("Reset to commit", words(&["reset", "--mixed", sha]), "Move the current branch to this commit and keep files in the working tree?"),
                    ("Undo last commit", words(&["reset", "--soft", "HEAD^"]), "Undo the last commit and keep its changes staged?"),
                ] {
                    if label == "Undo last commit" && !can_undo {
                        continue;
                    }
                    menu.push(entry(label, move |app, w, cx| {
                        app.confirm(prompt, args.clone(), w, cx)
                    }));
                }
                // Offered only for commits that are still this branch's own to rewrite.
                for (label, rewrite, prompt) in [
                    (
                        "Squash into previous commit",
                        git::Rewrite::Squash,
                        "Combine this commit with the one before it?",
                    ),
                    ("Move up", git::Rewrite::Later, "Move this commit after the one above it?"),
                    ("Move down", git::Rewrite::Earlier, "Move this commit before the one below it?"),
                ] {
                    let Some(plan) = repo.rewrite(sha, rewrite) else {
                        continue;
                    };
                    let what = if label.starts_with("Squash") { "squash" } else { "move" };
                    menu.push(entry(label, move |app, w, cx| {
                        let plan = plan.clone();
                        app.ask(
                            prompt,
                            "This rewrites commits that are not pushed yet. Uncommitted work is kept.",
                            "Continue",
                            w,
                            cx,
                            move |app, w, cx| {
                                app.undoable(what);
                                app.mutate("Rewriting commits…", w, cx, move |root| {
                                    git::apply_rewrite(root, &plan)
                                })
                            },
                        )
                    }));
                }
                if let Some(commit) = repo.commits.iter().find(|commit| commit.id == *sha) {
                    menu.extend(grow_entry(repo, &[commit]));
                    menu.extend(pick_entries(repo, &[commit]));
                }
                for (name, _) in repo.tags.iter().filter(|(_, commit)| commit == sha) {
                    let name = name.clone();
                    menu.push(entry(format!("Delete tag {name}"), move |app, w, cx| {
                        let deleted = name.clone();
                        app.ask(
                            &format!("Delete the tag {name}?"),
                            "The tag is removed from this repository. A copy that was pushed stays on the remote.",
                            "Delete tag",
                            w,
                            cx,
                            move |app, w, cx| {
                                let name = deleted.clone();
                                app.mutate("Deleting tag…", w, cx, move |root| git::delete_tag(root, &name))
                            },
                        )
                    }));
                }
                menu
            }));
        }

        let mut detail = column().flex_1().min_w_0().min_h_0().overflow_hidden();
        if repo.operation == Some("Bisect") {
            detail = detail.child(self.bisect_banner(repo, cx));
        }
        if self.show_graph {
            detail = detail.child(
                column()
                    .px_5()
                    .pt_3()
                    .gap_1()
                    .child(crate::branch_path::strip(
                        &repo.commits,
                        &repo.branch,
                        compact,
                        cx,
                    ))
                    .when(!repo.tags.is_empty(), |graph| {
                        graph.child(caption(
                            format!(
                                "Tags · {}",
                                repo.tags
                                    .iter()
                                    .take(5)
                                    .map(|(name, _)| name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                            cx,
                        ))
                    }),
            );
        }
        if let Some(commit) = repo
            .commits
            .iter()
            .find(|c| self.history_id.as_ref() == Some(&c.id))
        {
            let local = repo.unpushed.contains(&commit.id);
            // Side by side when there is a diff to split, as on the Changes page.
            let split = !self.details.patch.binary
                && self.details.commit_file.is_some()
                && if compact {
                    self.compact_split
                } else {
                    self.split
                };
            detail = detail
                .child(
                    column()
                        .id("commit-description")
                        .max_h(relative(0.32))
                        .flex_shrink_0()
                        .overflow_y_scrollbar()
                        .h_auto()
                        .px_5()
                        .py_3()
                        .gap_2()
                        .child(heading(match &run {
                            Some(run) => plural(run.len(), "commit", "commits"),
                            None => commit.subject.clone(),
                        }))
                        .child(
                            row()
                                .flex_wrap()
                                .gap_x_3()
                                .children(self.avatars.get(&commit.id).filter(|_| run.is_none()).map(
                                    |face| img(face.clone()).size(px(20.)).rounded_full().flex_shrink_0(),
                                ))
                                .child(caption(
                                    match &run {
                                        Some(run) if in_row => format!(
                                            "{} to {} · shown as one change",
                                            run[run.len() - 1].short,
                                            run[0].short
                                        ),
                                        Some(_) => "Not one after another, so there is no one change to show".to_owned(),
                                        None => format!("{} · {}", commit.author, commit.date),
                                    },
                                    cx,
                                ))
                                .when(run.is_none(), |meta| {
                                    meta.child(
                                        div()
                                            .font_family(cx.theme().mono_font_family.clone())
                                            .text_size(px(12.))
                                            .child(readable("commit-short", commit.short.clone())),
                                    )
                                })
                                .when(run.is_none() && !repo.upstream.is_empty(), |meta| {
                                    meta.child(
                                        row()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .size(px(10.))
                                                    .rounded_full()
                                                    .border_2()
                                                    .border_color(cx.theme().foreground)
                                                    .when(!local, |stop| {
                                                        stop.bg(cx.theme().foreground)
                                                    }),
                                            )
                                            .child(caption(
                                                if local {
                                                    "Not pushed".to_owned()
                                                } else {
                                                    format!("On {}", repo.upstream)
                                                },
                                                cx,
                                            )),
                                    )
                                })
                                .child(div().flex_1())
                                .child(actions),
                        )
                        .when(!self.details.commit_body.is_empty(), |p| {
                            p.child(div().child(self.details.commit_body.clone()))
                        }),
                )
                .when_some(self.details.commit_file.as_ref(), |p, path| {
                    let count = self.details.commit_files.len();
                    let toggle = (!self.details.patch.binary)
                        .then(|| self.split_toggle(split, compact, cx));
                    let context = (!self.details.patch.binary).then(|| {
                        let path = path.clone();
                        self.action("whole-file", self.context_label(), false, false, cx, move |app, w, cx| {
                            app.whole_file = !app.whole_file;
                            app.select_commit_file(path.clone(), w, cx);
                        })
                        .ghost()
                        .small()
                        .h(px(26.))
                    });
                    p.child(
                        row()
                            .flex_shrink_0()
                            .min_h(px(38.))
                            .px_5()
                            .bg(cx.theme().muted)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .one_line()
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
                                    .small()
                                    .h(px(26.)),
                                )
                            })
                            .children(context)
                            .children(toggle),
                    )
                    .when(count > 1 && self.show_history_files, |pane| {
                        pane.child(changed_paths)
                    })
                })
                .when(split, |pane| {
                    pane.child(side_labels(
                        if run.is_some() {
                            ["Before these commits", "After these commits"]
                        } else {
                            ["Before this commit", "This commit"]
                        },
                        cx,
                    ))
                })
                .map(|pane| {
                    if run.is_some() && !in_row {
                        pane.child(empty(
                            "Several separate commits",
                            "Cherry-pick them, squash them, or drag them onto another commit or a branch. A diff is shown for commits that follow one another.",
                            cx,
                        ))
                    } else {
                        pane.child(self.patch_view("commit-patch", split, false, cx))
                    }
                });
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

    /// One line of the branch list: a heading, a branch, a worktree or a stash.
    fn ref_line(&self, repo: &git::Snapshot, line: &RefLine, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        // The picked worktree, for as long as it is still one of the repository's.
        let worktree = self
            .worktree_selection
            .as_ref()
            .filter(|path| repo.worktrees.contains(path));
        match *line {
            RefLine::Heading(ref label) => section(label.clone(), cx).h(px(ROW)).into_any_element(),
            RefLine::Branch { group, remote, index } => {
                let names = match group {
                    RECENT_BRANCHES => &repo.recent,
                    LOCAL_BRANCHES => &repo.local,
                    _ => &repo.remote,
                };
                let name = &names[index];
                let branch = name.clone();
                let active = self.branch_selection.as_ref().map_or(
                    !remote
                        && name == &repo.branch
                        && self.stash_selection.is_none()
                        && worktree.is_none(),
                    |(n, r)| n == name && *r == remote,
                );
                let (_, quiet) = row_inks(active, cx);
                const TAG: f32 = 52.;
                let current = !remote && name == &repo.branch;
                let button = self.row_action(
                    format!("branch-{group}-{index}"),
                    name.clone(),
                    row_text(compact, 24. + 12. + if current { TAG + 8. } else { 0. }),
                    active,
                    cx,
                    move |app, _, cx| {
                        app.stash_selection = None;
                        app.worktree_selection = None;
                        app.branch_selection = Some((branch.clone(), remote));
                        app.details = Details::default();
                        cx.notify();
                    },
                );
                list_row(active, cx)
                    .h(px(ROW))
                    .child(div().flex_1().min_w_0().child(button))
                    .when(current, |line| {
                        line.child(
                            div()
                                .w(px(TAG))
                                .flex_shrink_0()
                                .text_right()
                                .text_size(px(12.))
                                .text_color(quiet)
                                .child("Current"),
                        )
                    })
                    .into_any_element()
            }
            RefLine::Worktree(index) => {
                let path = &repo.worktrees[index];
                let picked = path.clone();
                let active = worktree == Some(path);
                list_row(active, cx)
                    .h(px(ROW))
                    .child(div().flex_1().min_w_0().child(self.row_action(
                        format!("worktree-{index}"),
                        folder_name(path),
                        row_text(compact, 24. + 12.),
                        active,
                        cx,
                        move |app, _, cx| {
                            app.worktree_selection = Some(picked.clone());
                            app.stash_selection = None;
                            app.branch_selection = None;
                            app.details = Details::default();
                            cx.notify();
                        },
                    )))
                    .into_any_element()
            }
            RefLine::Stash(index) => {
                let (reference, title) = &repo.stashes[index];
                let stash = reference.clone();
                let subject = title.clone();
                let active = self.stash_selection.as_ref() == Some(reference);
                list_row(active, cx)
                    .h(px(ROW))
                    .child(div().flex_1().min_w_0().child(self.row_action(
                        format!("stash-{index}"),
                        title.clone(),
                        row_text(compact, 24. + 12.),
                        active,
                        cx,
                        move |app, w, cx| {
                            let reference = stash.clone();
                            app.stash_selection = Some(reference.clone());
                            app.worktree_selection = None;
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
                    )))
                    .into_any_element()
            }
        }
    }

    fn branches(&self, repo: &git::Snapshot, compact: bool, cx: &mut Context<Self>) -> Div {
        let query = self.filter.read(cx).value().to_lowercase();
        // The picked worktree, for as long as it is still one of the repository's.
        let worktree = self
            .worktree_selection
            .as_ref()
            .filter(|path| repo.worktrees.contains(path));
        let mut lines = Vec::new();
        // Recent branches lead while nothing is being searched for.
        let recent: &[String] = if query.is_empty() { &repo.recent } else { &[] };
        for (group, remote, names) in [
            (RECENT_BRANCHES, false, recent),
            (LOCAL_BRANCHES, false, repo.local.as_slice()),
            (REMOTE_BRANCHES, true, repo.remote.as_slice()),
        ] {
            let mut names = names
                .iter()
                .enumerate()
                .filter(|(_, name)| name.to_lowercase().contains(&query))
                .map(|(index, _)| RefLine::Branch { group, remote, index })
                .peekable();
            if names.peek().is_none() {
                continue;
            }
            lines.push(RefLine::Heading(group.into()));
            lines.extend(names);
        }
        if lines.is_empty() {
            lines.push(RefLine::Heading(
                if query.is_empty() {
                    "No branches yet"
                } else {
                    "No matching branches"
                }
                .into(),
            ));
        }
        if self.show_branch_tools {
            lines.push(RefLine::Heading(plural(repo.worktrees.len(), "worktree", "worktrees").into()));
            lines.extend((0..repo.worktrees.len()).map(RefLine::Worktree));
            lines.push(RefLine::Heading(plural(repo.stashes.len(), "stash", "stashes").into()));
            lines.extend((0..repo.stashes.len()).map(RefLine::Stash));
        }
        // Only the lines in view are built, so hundreds of remote branches cost no more than a few.
        let count = lines.len();
        let render = cx.processor(move |app, range: std::ops::Range<usize>, _, cx| {
            let Some(repo) = app.repo.as_ref() else {
                return Vec::new();
            };
            lines
                .get(range)
                .unwrap_or_default()
                .iter()
                .map(|line| app.ref_line(repo, line, compact, cx))
                .collect()
        });
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                uniform_list("ref-list", count, render)
                    .track_scroll(&self.ref_scroll)
                    .size_full(),
            )
            .vertical_scrollbar(&self.ref_scroll);
        let sidebar = sidebar(compact, cx)
            .child(
                self.list_head(
                    plural(repo.local.len(), "local branch", "local branches"),
                    format!("{} remote", grouped_count(repo.remote.len())),
                    "Filter branches",
                    cx,
                )
                .border_b_1()
                .border_color(rule(cx)),
            )
            .child(list)
            .child(
                row()
                    .flex_shrink_0()
                    .flex_wrap()
                    .p_3()
                    .gap_2()
                    .border_t_2()
                    .border_color(rule(cx))
                    .bg(cx.theme().muted)
                    .child(self.action(
                        "new-branch",
                        "New branch…",
                        false,
                        false,
                        cx,
                        |app, w, cx| app.open_form(Form::NewBranch(None), w, cx),
                    ))
                    .when(self.show_branch_tools, |p| {
                        p.child(self.action(
                            "new-worktree",
                            "New worktree…",
                            false,
                            false,
                            cx,
                            |app, w, cx| app.open_form(Form::NewWorktree, w, cx),
                        ))
                    })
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
                                if !app.show_branch_tools {
                                    app.worktree_selection = None;
                                    if app.stash_selection.take().is_some() {
                                        app.details = Details::default();
                                    }
                                }
                                cx.notify();
                            },
                        )
                        .ghost(),
                    ),
            );
        let mut detail = column().flex_1().min_w_0().min_h_0().overflow_hidden();
        if let Some(path) = worktree {
            let folder = PathBuf::from(path);
            // Git lists the repository's own folder first. It is not a worktree to move or
            // remove, and neither is the one this window has open.
            let main = repo.worktrees.first() == Some(path);
            let open = folder == repo.root;
            let (renamed, removed) = (path.clone(), words(&["worktree", "remove", "--", path]));
            detail = detail.child(
                column()
                    .flex_shrink_0()
                    .px_5()
                    .pt_3()
                    .pb_3()
                    .gap_2()
                    .child(title(folder_name(path), compact))
                    .child(caption(
                        format!(
                            "{} \u{b7} {path}",
                            match (open, main) {
                                (true, _) => "Open in this window",
                                (_, true) => "The repository's own folder",
                                _ => "Linked worktree",
                            }
                        ),
                        cx,
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .gap_2()
                            .child(self.action(
                                "open-worktree",
                                "Open worktree",
                                true,
                                open,
                                cx,
                                move |app, w, cx| app.open(folder.clone(), w, cx),
                            ))
                            .child(self.action(
                                "rename-worktree",
                                "Rename…",
                                false,
                                open || main,
                                cx,
                                move |app, w, cx| {
                                    app.open_form(Form::RenameWorktree(renamed.clone()), w, cx)
                                },
                            ))
                            .child(self.action(
                                "delete-worktree",
                                "Delete worktree",
                                false,
                                open || main,
                                cx,
                                move |app, w, cx| {
                                    let removed = removed.clone();
                                    app.ask(
                                        "Delete this worktree?",
                                        "Its folder is removed. The branch and its commits stay in the repository.",
                                        "Delete worktree",
                                        w,
                                        cx,
                                        move |app, w, cx| {
                                            app.worktree_selection = None;
                                            app.command(removed, "Deleting worktree…", w, cx)
                                        },
                                    )
                                },
                            )),
                    ),
            );
        } else if let Some(reference) = &self.stash_selection {
            detail = detail.child(
                column()
                    .flex_shrink_0()
                    .px_5()
                    .pt_3()
                    .pb_3()
                    .gap_2()
                    .child(title(
                        repo.stashes
                            .iter()
                            .find(|(key, _)| key == reference)
                            .map(|(_, subject)| subject)
                            .unwrap_or(reference)
                            .clone(),
                        compact,
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                self.git_button(
                                    "restore-stash",
                                    "Restore changes",
                                    words(&["stash", "apply", reference]),
                                    Some(
                                        "Apply this stash to the working tree? The stash will be kept.",
                                    ),
                                    cx,
                                )
                                .primary(),
                            )
                            .child(self.git_button(
                                "drop-stash",
                                "Discard stash",
                                words(&["stash", "drop", reference]),
                                Some("Permanently discard this stash?"),
                                cx,
                            )),
                    ),
            );
        } else {
            let (name, remote) = self
                .branch_selection
                .clone()
                .unwrap_or((repo.branch.clone(), false));
            let current = !remote && name == repo.branch;
            let mut lead = row().flex_wrap().gap_2();
            let mut combine = None;
            if !current {
                let branch = name.clone();
                let switch = if remote {
                    words(&["switch", "--track", "--", &name])
                } else {
                    words(&["switch", "--", &name])
                };
                let target = name.clone();
                lead = lead
                    .child(self.action(
                        "switch",
                        "Switch to this branch",
                        true,
                        false,
                        cx,
                        move |app, w, cx| app.switch_branch(switch.clone(), target.clone(), w, cx),
                    ))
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
                    ));
                let merge = |key: &'static str, label: &'static str, squash, cx: &mut Context<Self>| {
                    let branch = name.clone();
                    self.action(key, label, false, false, cx, move |app, w, cx| {
                        app.merge_branch(branch.clone(), squash, w, cx)
                    })
                };
                combine = Some(
                    row()
                        .child(merge("merge", "Merge into current", false, cx))
                        .child(self.git_button(
                            "rebase",
                            "Rebase current onto this",
                            words(&["rebase", "--", &name]),
                            Some("Rebase the current branch onto the selected branch?"),
                            cx,
                        ))
                        .child(merge("squash", "Squash and merge", true, cx)),
                );
            }
            if current {
                lead = lead.child(self.action(
                    "preview-pull-request",
                    "Preview pull request",
                    false,
                    repo.origin.is_none(),
                    cx,
                    |app, w, cx| app.create_pull_request(w, cx),
                ));
            }
            let viewed = name.clone();
            lead = lead.child(self.action(
                "branch-github",
                "View on GitHub",
                false,
                repo.origin.is_none(),
                cx,
                move |app, _, cx| {
                    // The page is on the origin repository, so its remote name is dropped.
                    let branch = viewed.strip_prefix("origin/").unwrap_or(&viewed);
                    app.view_on_github(&format!("/tree/{}", github::encoded(branch)), cx);
                },
            ));
            let mut manage = None;
            if remote {
                let deleted = name.clone();
                manage = Some(row().child(self.action(
                    "delete-remote-branch",
                    "Delete remote branch",
                    false,
                    false,
                    cx,
                    move |app, w, cx| {
                        let name = deleted.clone();
                        app.ask(
                            &format!("Delete {name} on the remote?"),
                            "The branch is removed for everyone who uses this remote. Local branches are kept.",
                            "Delete",
                            w,
                            cx,
                            move |app, w, cx| {
                                app.mutate("Deleting remote branch…", w, cx, move |root| {
                                    git::delete_remote_branch(root, &name)
                                })
                            },
                        );
                    },
                )));
            }
            if !remote && repo.local.contains(&name) {
                let selected = name.clone();
                let mut buttons = row().child(self.action(
                    "rename",
                    "Rename",
                    false,
                    false,
                    cx,
                    move |app, w, cx| app.open_form(Form::RenameBranch(selected.clone()), w, cx),
                ));
                if name != repo.branch {
                    buttons = buttons
                        .child(self.git_button(
                            "delete-branch",
                            "Delete merged branch",
                            words(&["branch", "-d", "--", &name]),
                            Some("Delete this local branch if it is fully merged?"),
                            cx,
                        ))
                        .child(self.git_button(
                            "force-delete-branch",
                            "Delete unmerged branch",
                            words(&["branch", "-D", "--", &name]),
                            Some(
                                "Delete this local branch even if its commits are not merged? Commits that exist only on it will be lost.",
                            ),
                            cx,
                        ));
                }
                manage = Some(buttons);
            }
            detail = detail
                .child(
                    column()
                        .flex_shrink_0()
                        .px_5()
                        .pt_3()
                        .pb_3()
                        .gap_2()
                        .child(title(name.clone(), compact))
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
                        ))
                        .child(lead.pt_1()),
                )
                .children(combine.map(|buttons| action_group("Combine", buttons, cx)))
                .children(manage.map(|buttons| action_group("Manage", buttons, cx)));
        }
        if self.stash_selection.is_some() || !self.details.title.is_empty() {
            let pull_request = self.details.pull_request.clone().filter(|_| self.stash_selection.is_none());
            let heading = match &pull_request {
                _ if self.stash_selection.is_some() => "Stashed changes".to_owned(),
                Some((base, commits)) => format!(
                    "Pull request into {base} · {}",
                    plural(*commits, "commit", "commits")
                ),
                None => "Commit comparison".to_owned(),
            };
            let open = pull_request.map(|(base, _)| {
                self.action("open-pull-request", "Create pull request", true, false, cx, move |app, _, cx| {
                    app.open_pull_request_form(&base, cx)
                })
                .h(px(30.))
            });
            detail = detail
                .child(
                    row()
                        .flex_shrink_0()
                        .justify_between()
                        .h(px(38.))
                        .px_5()
                        .bg(cx.theme().muted)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(readable("branch-patch-heading", heading))
                        .children(open),
                )
                .child(self.patch_view("branch-patch", false, false, cx));
        } else if worktree.is_none()
            && self
                .branch_selection
                .as_ref()
                .is_none_or(|(name, _)| *name == repo.branch)
        {
            if let Some(commit) = repo.commits.first() {
                let local = repo.unpushed.contains(&commit.id);
                detail = detail.child(
                    column()
                        .px_5()
                        .py_3()
                        .gap_2()
                        .border_t_2()
                        .border_color(rule(cx))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(cx.theme().muted_foreground)
                                .child(readable("latest-commit-heading", "Latest commit")),
                        )
                        .child(
                            row()
                                .gap_2()
                                .child(stop(10., !local, cx.theme().foreground))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_size(px(12.))
                                        .child(readable(
                                            "latest-commit-short",
                                            commit.short.clone(),
                                        )),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .one_line()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(readable(
                                            "latest-commit-subject",
                                            commit.subject.clone(),
                                        )),
                                ),
                        )
                        .child(caption(
                            if local {
                                format!("{} · {} · not pushed", commit.author, commit.date)
                            } else {
                                format!("{} · {}", commit.author, commit.date)
                            },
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
        let state = self.pull_requests.as_ref();
        let requests = state.and_then(|result| result.as_ref().ok());
        let listing = requests.is_some_and(|requests| !requests.is_empty());
        // With a list on screen the next step is checking out a branch; without one it is
        // opening a pull request.
        let create = self.action(
            "new-pr",
            "New pull request…",
            !listing,
            false,
            cx,
            |app, w, cx| app.create_pull_request(w, cx),
        );
        let issue = self
            .action(
                "new-issue",
                "New issue…",
                false,
                false,
                cx,
                |app, _, cx| app.view_on_github("/issues/new", cx),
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
        if !listing {
            let has_remote = repo.origin.is_some() || !repo.remote.is_empty();
            let mut content = column().w_full().max_w(px(690.)).p_6().gap_3();
            if !has_remote {
                content = content
                    .child(title("No GitHub remote", compact))
                    .child(caption(
                        "Connect this repository to GitHub to review pull requests.",
                        cx,
                    ))
                    .child(row().child(self.action(
                        "pr-remote",
                        "Set remote URL…",
                        true,
                        false,
                        cx,
                        |app, w, cx| app.open_form(Form::Remote, w, cx),
                    )));
            } else if self.pull_task.is_some() {
                content = content
                    .child(title("Loading pull requests", compact))
                    .child(caption("Looking for open pull requests…", cx));
            } else if let Some(Err(reason)) = state {
                content = content
                    .child(title("Couldn’t load pull requests", compact))
                    .child(
                        div()
                            .text_color(cx.theme().danger)
                            .child(readable("pr-error", reason.clone())),
                    )
                    .child(
                        row().gap_2().child(reload).child(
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
                    .child(title("No open pull requests", compact))
                    .child(caption(
                        "Open one to ask someone to review changes from a branch.",
                        cx,
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .gap_2()
                            .child(create)
                            .child(issue)
                            .child(reload.ghost()),
                    );
            } else {
                content = content
                    .child(title("Pull requests not loaded", compact))
                    .child(caption(
                        "Load open pull requests to review a branch and its checks.",
                        cx,
                    ))
                    .child(row().child(reload));
            }
            return column().size_full().child(content);
        }
        let requests = requests.expect("nonempty pull request list");
        let query = self.filter.read(cx).value().to_lowercase();
        let mut list = scroller("pr-list");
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
            let (_, quiet) = row_inks(selected, cx);
            list = list.child(
                div()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new(format!("pr-{}", pr.number))
                            .named(format!("#{} {}", pr.number, pr.title))
                            .option(selected)
                            .map(|b| list_style(b, selected, cx))
                            .w_full()
                            .h(px(52.))
                            .px_3()
                            .rounded(px(0.))
                            .disabled(self.busy)
                            .justify_start()
                            .child(
                                row()
                                    .w(px(row_text(compact, 24.)))
                                    .gap_3()
                                    .child(
                                        div()
                                            .w(px(48.))
                                            .flex_shrink_0()
                                            .font_family(cx.theme().mono_font_family.clone())
                                            .text_size(px(12.))
                                            .text_color(quiet)
                                            .child(format!("#{}", pr.number)),
                                    )
                                    .child(
                                        column()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .one_line()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(pr.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .one_line()
                                                    .text_size(px(12.))
                                                    .text_color(quiet)
                                                    .child(format!("{} into {}", pr.head, pr.base)),
                                            ),
                                    ),
                            )
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.pr_selection = Some(selection.clone());
                                app.details = Details::default();
                                app.inspect_pr_checks(&selection, window, cx);
                                cx.notify();
                            })),
                    ),
            );
        }
        if visible == 0 {
            list = list.child(section("No matching pull requests", cx));
        }
        let mut detail = column().flex_1().min_w_0().min_h_0().overflow_hidden();
        if let Some(pr) = &self.pr_selection {
            let checkout = pr.clone();
            let browser = pr.number.clone();
            let inspect = pr.clone();
            let mut checks = scroller("pr-checks-list");
            let (mut passed, mut failed, mut waiting) = (0, 0, 0);
            if self.details.title == "Checks" {
                if self.details.text.trim().is_empty() {
                    checks = checks.child(section("No checks reported for this pull request.", cx));
                }
                for (ix, line) in self.details.text.lines().enumerate() {
                    let fields: Vec<_> = line.split('\t').collect();
                    if fields.len() < 4 {
                        continue;
                    }
                    let state = fields[1];
                    let tone = match fields[2] {
                        "pass" => {
                            passed += 1;
                            cx.theme().success
                        }
                        "fail" | "cancel" => {
                            failed += 1;
                            cx.theme().danger
                        }
                        _ => {
                            waiting += 1;
                            cx.theme().muted_foreground
                        }
                    };
                    let mut item = row()
                        .min_h(px(ROW))
                        .flex_shrink_0()
                        .px_5()
                        .gap_3()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .w(px(96.))
                                .flex_shrink_0()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tone)
                                .child(
                                    match state {
                                        "SUCCESS" => "Passed",
                                        "FAILURE" | "ERROR" => "Failed",
                                        "TIMED_OUT" => "Timed out",
                                        "STARTUP_FAILURE" => "Did not start",
                                        "ACTION_REQUIRED" => "Needs action",
                                        "CANCELLED" => "Cancelled",
                                        "SKIPPED" => "Skipped",
                                        "NEUTRAL" => "Neutral",
                                        "IN_PROGRESS" => "In progress",
                                        "QUEUED" | "PENDING" => "Queued",
                                        other => other,
                                    }
                                    .to_owned(),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .one_line()
                                .child(fields[0].to_owned()),
                        );
                    if fields[2] == "fail"
                        && let Some(run) = fields[3]
                            .split_once("/actions/runs/")
                            .and_then(|(_, tail)| tail.split('/').next())
                            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                    {
                        let run = run.to_owned();
                        item = item.child(
                            self.action(
                                format!("rerun-{ix}"),
                                "Re-run failed jobs",
                                false,
                                false,
                                cx,
                                move |app, w, cx| {
                                    let (Some(session), Some(slug)) =
                                        (app.session(), app.github_slug())
                                    else {
                                        app.report(github::SIGNED_OUT, true, cx);
                                        return;
                                    };
                                    let run = run.clone();
                                    app.external(
                                        "Requesting workflow re-run…",
                                        w,
                                        cx,
                                        move |_| {
                                            github::rerun_failed(&session, &slug, &run).map(|()| {
                                                "Re-run requested. Refresh checks to see progress."
                                                    .into()
                                            })
                                        },
                                    );
                                },
                            )
                            .small()
                            .h(px(26.)),
                        );
                    }
                    checks = checks.child(item);
                }
            }
            let mut tallies = Vec::new();
            for (count, word) in [(passed, "passed"), (failed, "failed"), (waiting, "other")] {
                if count > 0 {
                    tallies.push(format!("{count} {word}"));
                }
            }
            detail = detail
                .child(
                    column()
                        .flex_shrink_0()
                        .px_5()
                        .pt_3()
                        .pb_3()
                        .gap_2()
                        .child(title(format!("#{}  {}", pr.number, pr.title), compact))
                        .child(caption(
                            format!("Open · Merge {} into {}", pr.head, pr.base),
                            cx,
                        ))
                        .child(
                            row()
                                .flex_wrap()
                                .gap_2()
                                .pt_1()
                                .child(self.action(
                                    "pr-checkout",
                                    "Checkout branch",
                                    true,
                                    false,
                                    cx,
                                    move |app, w, cx| {
                                        let pr = checkout.clone();
                                        app.mutate(
                                            "Checking out pull request…",
                                            w,
                                            cx,
                                            move |root| {
                                                git::checkout_pull_request(
                                                    root,
                                                    &pr.number,
                                                    &pr.head,
                                                    pr.same_repository,
                                                )
                                            },
                                        );
                                    },
                                ))
                                .child(self.action(
                                    "pr-browser",
                                    "Open on GitHub",
                                    false,
                                    false,
                                    cx,
                                    move |app, _, cx| {
                                        app.view_on_github(&format!("/pull/{browser}"), cx)
                                    },
                                )),
                        ),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .h(px(38.))
                        .px_5()
                        .gap_3()
                        .bg(cx.theme().muted)
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(readable("pr-checks-heading", "Checks")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .one_line()
                                .text_size(px(13.))
                                .text_color(cx.theme().muted_foreground)
                                .child(readable("pr-checks-summary", tallies.join(" · "))),
                        )
                        .child(
                            self.action(
                                "pr-checks",
                                "Refresh checks",
                                false,
                                false,
                                cx,
                                move |app, w, cx| app.inspect_pr_checks(&inspect, w, cx),
                            )
                            .small()
                            .h(px(26.)),
                        ),
                )
                .child(checks);
        } else {
            detail = detail.child(empty(
                "No pull request selected",
                "Select a pull request to check out its branch or review checks.",
                cx,
            ));
        }
        let sidebar = sidebar(compact, cx)
            .child(
                self.list_head(
                    plural(
                        requests.len(),
                        "open pull request",
                        "open pull requests",
                    ),
                    if self.pull_task.is_some() {
                        "Refreshing…".to_owned()
                    } else {
                        String::new()
                    },
                    "Filter pull requests",
                    cx,
                )
                .border_b_1()
                .border_color(rule(cx)),
            )
            .child(list)
            .child(
                row()
                    .flex_shrink_0()
                    .flex_wrap()
                    .p_3()
                    .gap_2()
                    .border_t_2()
                    .border_color(rule(cx))
                    .bg(cx.theme().muted)
                    .child(create)
                    .child(issue)
                    .child(reload.ghost()),
            );
        div().flex().flex_1().min_h_0().child(sidebar).child(detail)
    }

    /// Suggestions for the `:emoji:`, `@mention` or `#issue` being typed in the commit field
    /// last used, and fixes for the words the spell checker does not know.
    fn compose_help(&self, cx: &mut Context<Self>) -> Option<Div> {
        let description = self.composing_description;
        let (text, cursor) = if description {
            let field = self.description.read(cx);
            (field.value().to_string(), field.cursor())
        } else {
            let field = self.message.read(cx);
            (field.value().to_string(), field.cursor())
        };
        let mut buttons = Vec::new();
        let loaded = self.github_slug().is_some_and(|slug| slug == self.helpers.slug);
        if let Some((start, sign, query)) = compose::token(&text, cursor).filter(|_| loaded) {
            let was = text[start..cursor].to_owned();
            for (index, (label, put)) in compose::suggest(sign, query, &self.helpers).into_iter().enumerate() {
                let was = was.clone();
                buttons.push(
                    self.action(format!("suggest-{index}"), label, false, false, cx, move |app, window, cx| {
                        app.put(description, start..cursor, &was, &put, window, cx)
                    })
                    .small(),
                );
            }
        }
        // A fix applies only while its word is still where it was found.
        let summary = self.message.read(cx).value().to_string();
        let body = self.description.read(cx).value().to_string();
        let current = self.spelling.iter().filter(|(description, word)| {
            let text = if *description { &body } else { &summary };
            text.get(word.range.clone()) == Some(word.word.as_str())
        });
        let mut unknown = Vec::new();
        for (index, (description, word)) in current.take(4).enumerate() {
            let Some(fix) = word.suggestions.first() else {
                unknown.push(word.word.clone());
                continue;
            };
            let (description, range, was, fix) = (*description, word.range.clone(), word.word.clone(), fix.clone());
            buttons.push(
                self.action(format!("spelling-{index}"), format!("{was} → {fix}"), false, false, cx, move |app, window, cx| {
                    app.put(description, range.clone(), &was, &fix, window, cx)
                })
                .small(),
            );
        }
        if buttons.is_empty() && unknown.is_empty() {
            return None;
        }
        Some(
            row()
                .flex_wrap()
                .children(buttons)
                .when(!unknown.is_empty(), |row| {
                    row.child(caption(format!("Not in the dictionary: {}", unknown.join(", ")), cx))
                }),
        )
    }

    /// The misspelled words of the summary, or of the description, still where they were found.
    fn misspellings(&self, description: bool, cx: &App) -> Vec<compose::Misspelling> {
        let text = if description {
            self.description.read(cx).value()
        } else {
            self.message.read(cx).value()
        };
        self.spelling
            .iter()
            .filter(|(field, word)| *field == description && text.get(word.range.clone()) == Some(word.word.as_str()))
            .map(|(_, word)| word.clone())
            .collect()
    }

    /// Wavy lines under the misspelled words of the summary or the description, drawn over
    /// the field once it has laid out its text.
    fn underlines(&self, description: bool, cx: &App) -> impl IntoElement {
        let words: Vec<_> = self.misspellings(description, cx).into_iter().map(|word| word.range).collect();
        let color = cx.theme().danger;
        let (summary, body) = (self.message.clone(), self.description.clone());
        // Where a range of the field's text is drawn, and the part of the field that shows text.
        macro_rules! locate {
            ($field:expr, $range:expr, $window:expr, $cx:expr) => {
                $field.update($cx, |input, cx| {
                    let utf16 = {
                        let text = input.value();
                        let count = |at: usize| text.get(..at).map(|before| before.encode_utf16().count());
                        count($range.start)?..count($range.end)?
                    };
                    let shown = input.text_bounds()?;
                    Some((input.bounds_for_range(utf16, shown, $window, cx)?, input.input_bounds()))
                })
            };
        }
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                for range in &words {
                    let found = if description {
                        locate!(body, range, window, cx)
                    } else {
                        locate!(summary, range, window, cx)
                    };
                    let Some((word, shown)) = found else {
                        continue;
                    };
                    let style = UnderlineStyle { thickness: gpui::px(1.), color: Some(color), wavy: true };
                    // A word scrolled out of the field is not marked.
                    window.with_content_mask(Some(ContentMask { bounds: shown }), |window| {
                        window.paint_underline(
                            gpui::point(word.left(), word.bottom() - gpui::px(3.)),
                            word.size.width,
                            &style,
                        )
                    });
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn fix_spelling(&mut self, fix: &FixSpelling, window: &mut Window, cx: &mut Context<Self>) {
        let range = fix.start..fix.start + fix.word.len();
        self.put(fix.description, range, &fix.word, &fix.fix, window, cx)
    }

    /// The right-click menu of the summary or the description: the fixes for a misspelled
    /// word clicked on, then the field's usual items, which a menu of GitDesk's own replaces.
    fn spelling_menu(
        &self,
        description: bool,
        cx: &App,
    ) -> impl Fn(gpui_component::native_menu::NativeMenu, &mut Window, &mut App) -> gpui_component::native_menu::NativeMenu + 'static
    {
        let words = self.misspellings(description, cx);
        let (summary, body) = (self.message.clone(), self.description.clone());
        move |mut menu, _, cx| {
            let (clicked, selected) = if description {
                let input = body.read(cx);
                (input.context_menu_offset(), !input.selected_range().is_empty())
            } else {
                let input = summary.read(cx);
                (input.context_menu_offset(), !input.selected_range().is_empty())
            };
            let word = clicked.and_then(|at| words.iter().find(|word| word.range.start <= at && at <= word.range.end));
            if let Some(word) = word {
                for fix in &word.suggestions {
                    let fix = FixSpelling {
                        description,
                        start: word.range.start,
                        word: word.word.clone(),
                        fix: fix.clone(),
                    };
                    menu = menu.menu(fix.fix.clone(), Box::new(fix));
                }
                if word.suggestions.is_empty() {
                    menu = menu.menu_with_disabled("No suggestions", true, Box::new(NoAction));
                }
                menu = menu.separator();
            }
            use gpui_component::input as field;
            menu.menu_with_disabled("Cut", !selected, Box::new(field::Cut))
                .menu_with_disabled("Copy", !selected, Box::new(field::Copy))
                .menu("Paste", Box::new(field::Paste))
                .separator()
                .menu("Select All", Box::new(field::SelectAll))
        }
    }

    pub(super) fn inspect_pr_checks(
        &mut self,
        pr: &github::PullRequest,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(session), Some(slug)) = (self.session(), self.github_slug()) else {
            return;
        };
        let sha = pr.sha.clone();
        self.inspect("Checks".into(), window, cx, move |_| {
            github::checks(&session, &slug, &sha)
        });
    }

    /// Asks GitHub for the rules on the open branch, once for each repository and branch.
    /// shortcut: a lookup that fails is not tried again until the branch or repository
    /// changes; retry on the next fetch if that proves too sticky.
    fn want_rules(&mut self, window: &Window, cx: &mut Context<Self>) {
        let wanted = self.repo.as_ref().filter(|repo| !repo.branch.is_empty()).and_then(|repo| {
            Some((self.session()?, self.github_slug()?, repo.branch.clone(), repo.root.clone()))
        });
        let Some((session, slug, branch, root)) = wanted else {
            self.rules_for = None;
            self.rules = None;
            self.rules_task = None;
            return;
        };
        let key = (slug, branch);
        if self.rules_for.as_ref() == Some(&key) {
            return;
        }
        self.rules_for = Some(key.clone());
        self.rules = None;
        let (slug, branch) = key.clone();
        let work = cx.background_executor().spawn(async move {
            let found = github::branch_rules(&session, &slug, &branch)?;
            let config = |args: &[&str]| git::git(&root, args).map(|value| value.trim().to_owned()).unwrap_or_default();
            Ok::<_, String>(BranchCheck {
                found,
                email: config(&["config", "--get", "user.email"]),
                signs: config(&["config", "--type=bool", "--get", "commit.gpgsign"]) == "true",
            })
        });
        self.rules_task = Some(cx.spawn_in(window, async move |view, cx| {
            let check = work.await;
            let _ = view.update(cx, |app, cx| {
                if app.rules_for.as_ref() == Some(&key) {
                    app.rules = check.ok();
                    app.rules_task = None;
                    cx.notify();
                }
            });
        }));
    }

    /// The commit message as `commit` writes it: the summary, then the description and any
    /// co-author. Nothing until there is a summary.
    fn commit_message(&self, cx: &App) -> String {
        let mut message = self.message.read(cx).value().trim().to_owned();
        if message.is_empty() {
            return message;
        }
        let mut body = self.description.read(cx).value().trim().to_owned();
        let coauthor = self.coauthor.read(cx).value();
        if !coauthor.trim().is_empty() {
            if !body.is_empty() {
                body.push_str("\n\n");
            }
            body.push_str(&format!("Co-authored-by: {}", coauthor.trim()));
        }
        if !body.is_empty() {
            message.push_str("\n\n");
            message.push_str(&body);
        }
        message
    }

    /// The rulesets' patterns that the commit as it stands breaks, on its message or on the
    /// email Git commits with.
    pub(super) fn rule_breaks(&self, cx: &App) -> Vec<String> {
        let Some(check) = &self.rules else {
            return Vec::new();
        };
        let message = self.commit_message(cx);
        check
            .found
            .patterns
            .iter()
            .filter(|pattern| {
                let text = match pattern.of {
                    github::Subject::Message => &message,
                    _ => &check.email,
                };
                !text.is_empty() && pattern.broken_by(text)
            })
            .map(github::Pattern::describe)
            .collect()
    }

    pub(super) fn load_pulls(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(root) = self.root() else {
            return;
        };
        if self.pull_task.is_some() {
            return;
        }
        let (session, slug) = (self.session(), self.github_slug());
        let work = cx.background_executor().spawn(async move {
            let requests = match (session, slug) {
                (None, _) => Err("Sign in to GitHub to see this repository's pull requests.".into()),
                (_, None) => Err("The origin remote of this repository is not on github.com.".into()),
                (Some(session), Some(slug)) => github::pull_requests(&session, &slug),
            };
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
                        && let Some(pr) = app.pr_selection.clone()
                    {
                        app.inspect_pr_checks(&pr, window, cx);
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

    fn settings(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let tabs = [
            (SettingsTab::Accounts, "Accounts"),
            (SettingsTab::Git, "Git"),
            (SettingsTab::Integrations, "Integrations"),
            (SettingsTab::Appearance, "Appearance"),
            (SettingsTab::Updates, "Updates"),
        ];
        let rail = column()
            .w(px(if narrow { 150. } else { 200. }))
            .flex_shrink_0()
            .border_r_2()
            .border_color(rule(cx))
            .children(tabs.into_iter().map(|(tab, label)| {
                let selected = self.settings_tab == tab;
                list_row(selected, cx).pr_0().child(
                    Button::new(format!("settings-{label}"))
                        .named(label)
                        .selection(selected)
                        .map(|b| clear_style(b, selected, cx))
                        .disabled(self.busy)
                        .w_full()
                        .h(px(ROW))
                        .px_3()
                        .rounded(px(0.))
                        .justify_start()
                        .label(label)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.settings_tab = tab;
                            if tab == SettingsTab::Accounts {
                                app.refresh_accounts(cx);
                            }
                            cx.notify();
                        })),
                )
            }));
        let hairline = cx.theme().border;
        // One setting: its name in a fixed column, its controls beside it.
        let setting = |label: &'static str, content: Div| {
            div()
                .flex()
                .when(narrow, |line| line.flex_col().gap_2())
                .when(!narrow, |line| line.items_start().gap_5())
                .py_4()
                .border_b_1()
                .border_color(hairline)
                .child(
                    div()
                        .w(px(180.))
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(readable(format!("setting-{label}"), label)),
                )
                .child(content.flex_1().min_w_0().gap_2())
        };
        let (name, settings) = match self.settings_tab {
            SettingsTab::Updates => {
                let (status, available) = match &self.update {
                    update::Status::Unchecked => ("Not checked yet.".to_owned(), None),
                    update::Status::Checking => {
                        ("Checking GitHub for a newer release…".to_owned(), None)
                    }
                    update::Status::Current => ("You have the latest release.".to_owned(), None),
                    update::Status::Available(tag) => {
                        (format!("GitDesk {tag} is available."), Some(tag.clone()))
                    }
                    update::Status::Failed(reason) => (reason.clone(), None),
                };
                let failed = matches!(self.update, update::Status::Failed(_));
                let checking = matches!(self.update, update::Status::Checking);
                let mut actions = row().flex_wrap().gap_2();
                if let Some(tag) = available {
                    let notes = format!("{}/tag/{tag}", update::RELEASES);
                    if update::INSTALLS {
                        actions = actions.child(self.action(
                            "install-update",
                            "Download and install",
                            true,
                            false,
                            cx,
                            move |app, w, cx| app.install_update(tag.clone(), w, cx),
                        ));
                    }
                    actions = actions.child(self.action(
                        "release-notes",
                        if update::INSTALLS {
                            "Release notes"
                        } else {
                            "Open download page"
                        },
                        !update::INSTALLS,
                        false,
                        cx,
                        move |_, _, cx| cx.open_url(&notes),
                    ));
                }
                (
                    "Updates",
                    vec![
                        setting(
                            "Installed version",
                            column()
                                .child(
                                    div()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .child(readable(
                                            "update-version",
                                            format!("GitDesk {}", update::CURRENT),
                                        )),
                                )
                                .child(
                                    div()
                                        .when(failed, |line| line.text_color(cx.theme().danger))
                                        .child(readable("update-status", status)),
                                )
                                .child(actions.child(self.action(
                                    "check-updates",
                                    "Check for updates",
                                    false,
                                    checking,
                                    cx,
                                    |app, _, cx| app.check_updates(false, cx),
                                ))),
                        ),
                        setting(
                            "Source",
                            column().child(caption(
                                if cfg!(target_os = "macos") {
                                    "Updates come from GitHub Releases. Each download is checked against the release checksums, and against its Sigstore signature when GitHub CLI is signed in. macOS asks for an administrator's password to install it."
                                } else if cfg!(windows) {
                                    "Updates come from GitHub Releases. Each download is checked against the release checksums, and against its Sigstore signature when GitHub CLI is signed in."
                                } else {
                                    "Updates come from GitHub Releases. Download the package for your system from the release page."
                                },
                                cx,
                            )),
                        ),
                    ],
                )
            }
            SettingsTab::Appearance => {
                let choices = [Appearance::Light, Appearance::Dark, Appearance::System]
                    .into_iter()
                    .map(|theme| {
                        let on = self.appearance == theme;
                        self.action(
                            theme.label(),
                            theme.label(),
                            false,
                            false,
                            cx,
                            move |app, w, cx| app.set_appearance(theme, w, cx),
                        )
                        .map(|b| list_style(b, on, cx))
                        .selection(on)
                        .rounded(px(0.))
                        .h(px(32.))
                    })
                    .collect::<Vec<_>>();
                let chosen = TEXT_SIZE.load(std::sync::atomic::Ordering::Relaxed);
                let sizes = TEXT_SIZES
                    .into_iter()
                    .map(|percent| {
                        let on = chosen == percent;
                        let label = match percent {
                            0 => "System".to_owned(),
                            percent => format!("{percent}%"),
                        };
                        self.action(
                            format!("text-size-{percent}"),
                            label,
                            false,
                            false,
                            cx,
                            move |app, w, cx| app.set_text_size(percent, w, cx),
                        )
                        .map(|b| list_style(b, on, cx))
                        .selection(on)
                        .rounded(px(0.))
                        .h(px(32.))
                    })
                    .collect::<Vec<_>>();
                (
                    "Appearance",
                    vec![
                        setting(
                            "Color theme",
                            column()
                                .child(row().child(segmented(cx).children(choices)))
                                .child(caption(
                                    "System Default follows your operating system appearance.",
                                    cx,
                                )),
                        ),
                        setting(
                            "Text size",
                            column()
                                .child(row().child(segmented(cx).children(sizes)))
                                .child(caption(
                                    if cfg!(windows) {
                                        "System follows Text size in Windows Accessibility settings."
                                    } else {
                                        "System matches your display scaling."
                                    },
                                    cx,
                                )),
                        ),
                    ],
                )
            }
            SettingsTab::Accounts => {
                let mut github = column();
                let mut author = column();
                if let Some(accounts) = &self.accounts {
                    github = match &accounts.profile {
                        Ok((login, name)) => {
                            let url = format!("https://github.com/{login}");
                            let mut identity = column().min_w_0().flex_1();
                            if !name.is_empty() {
                                identity = identity.child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(readable("account-name", name.clone())),
                                );
                            }
                            identity = identity
                                .child(readable("account-login", format!("@{login}")))
                                .child(caption(
                                    match self.session().map(|session| session.source) {
                                        Some(github::Source::Cli) => {
                                            "Signed in through GitHub CLI. Sign out there with gh auth logout."
                                        }
                                        _ => "Signed in through Git's credential manager",
                                    },
                                    cx,
                                ));
                            github.child(
                                row()
                                    .items_start()
                                    .gap_3()
                                    .flex_wrap()
                                    .child(identity)
                                    .child(self.action(
                                        "view-profile",
                                        "View profile",
                                        false,
                                        false,
                                        cx,
                                        move |_, _, cx| cx.open_url(&url),
                                    )),
                            )
                        }
                        Err(reason) => github.child(readable("account-error", reason.clone())),
                    };
                    if !accounts.saved_logins.is_empty() {
                        github = github.child(caption(
                            format!(
                                "Saved in Git Credential Manager: {}",
                                accounts.saved_logins.join(", ")
                            ),
                            cx,
                        ));
                    }
                    author = author.child(caption(
                        if self.repo.is_some() {
                            "Commit identity for this repository"
                        } else {
                            "Default commit identity"
                        },
                        cx,
                    ));
                    for (label, value) in [
                        ("Name", &accounts.author_name),
                        ("Email", &accounts.author_email),
                    ] {
                        author = author.child(
                            row()
                                .gap_3()
                                .child(div().w(px(60.)).flex_shrink_0().child(caption(label, cx)))
                                .child(div().flex_1().min_w_0().child(readable(
                                    format!("author-{label}"),
                                    if value.is_empty() {
                                        "Unconfigured".to_owned()
                                    } else {
                                        value.clone()
                                    },
                                ))),
                        );
                    }
                } else {
                    github = github.child(caption("Checking your account…", cx));
                }
                (
                    "Accounts",
                    vec![
                        setting(
                            "GitHub.com",
                            github.child({
                                let mut actions = row().flex_wrap().gap_2();
                                match self.session().map(|session| session.source) {
                                    None => {
                                        actions = actions
                                            .child(self.action(
                                                "account-sign-in",
                                                "Sign in with your browser",
                                                true,
                                                matches!(self.account, Account::Checking),
                                                cx,
                                                |app, w, cx| app.sign_in(w, cx),
                                            ))
                                            .child(self.action(
                                                "account-token",
                                                "Use a token…",
                                                false,
                                                false,
                                                cx,
                                                |app, w, cx| app.open_form(Form::Token, w, cx),
                                            ));
                                    }
                                    Some(github::Source::Git) => {
                                        let login = self
                                            .accounts
                                            .as_ref()
                                            .and_then(|accounts| accounts.profile.as_ref().ok())
                                            .map(|(login, _)| login.clone())
                                            .unwrap_or_default();
                                        actions = actions.child(self.action(
                                            "account-sign-out",
                                            "Sign out",
                                            false,
                                            false,
                                            cx,
                                            move |app, w, cx| {
                                                let login = login.clone();
                                                app.ask(
                                                    "Sign out of GitHub?",
                                                    "Git forgets the saved sign-in too, so fetch, pull and push will ask for it again.",
                                                    "Sign out",
                                                    w,
                                                    cx,
                                                    move |app, w, cx| app.sign_out(login, w, cx),
                                                );
                                            },
                                        ));
                                    }
                                    Some(github::Source::Cli) => {}
                                }
                                actions.child(self.action(
                                    "auth-refresh",
                                    "Refresh",
                                    false,
                                    self.accounts.is_none(),
                                    cx,
                                    |app, _, cx| app.refresh_accounts(cx),
                                ))
                            }),
                        ),
                        setting(
                            "Git author",
                            author.child(row().child(self.action(
                                "account-author",
                                "Set author identity",
                                false,
                                self.repo.is_none(),
                                cx,
                                |app, w, cx| app.open_form(Form::Identity, w, cx),
                            ))),
                        ),
                        setting(
                            "GitHub Enterprise",
                            column()
                                .child(caption(
                                    "Browse repositories on an Enterprise host signed in through GitHub CLI.",
                                    cx,
                                ))
                                .child(row().child(self.action(
                                    "enterprise-repos",
                                    "Browse repositories",
                                    false,
                                    false,
                                    cx,
                                    |app, w, cx| {
                                        app.navigate(Page::Repositories, w, cx);
                                        app.open_form(Form::Clone, w, cx);
                                        app.change_clone_source(CloneSource::Enterprise, w, cx);
                                    },
                                ))),
                        ),
                    ],
                )
            }
            SettingsTab::Git => (
                "Git",
                vec![setting(
                    "This repository",
                    column()
                        .child(caption(
                            "Set the author and remote for the current repository.",
                            cx,
                        ))
                        .child(
                            row()
                                .flex_wrap()
                                .gap_2()
                                .child(self.action(
                                    "identity",
                                    "Set author identity",
                                    false,
                                    self.repo.is_none(),
                                    cx,
                                    |app, w, cx| app.open_form(Form::Identity, w, cx),
                                ))
                                .child(self.action(
                                    "settings-origin",
                                    "Change origin URL",
                                    false,
                                    self.repo.is_none(),
                                    cx,
                                    |app, w, cx| app.open_form(Form::Remote, w, cx),
                                )),
                        ),
                )],
            ),
            SettingsTab::Integrations => {
                // One button per detected editor that is not already the default.
                let default = self.default_editor().map(|editor| editor.path.clone());
                let mut choices = row().flex_wrap().gap_2().child(self.action(
                    "choose-editor",
                    "Choose application",
                    false,
                    false,
                    cx,
                    |app, w, cx| app.choose_editor(w, cx),
                ));
                for (ix, editor) in self
                    .found
                    .iter()
                    .enumerate()
                    .filter(|(_, editor)| Some(&editor.path) != default.as_ref())
                {
                    let path = editor.path.clone();
                    choices = choices.child(self.action(
                        format!("use-editor-{ix}"),
                        format!("Use {}", editor.name),
                        false,
                        false,
                        cx,
                        move |app, _, cx| app.set_editor(path.clone(), cx),
                    ));
                }
                (
                    "Integrations",
                    vec![
                        setting(
                            "External editor",
                            column()
                                .child(readable(
                                    "editor-name",
                                    self.default_editor()
                                        .map(|editor| editor.name.clone())
                                        .unwrap_or_else(|| {
                                            "No editor was found. Choose the application GitDesk opens for this repository.".into()
                                        }),
                                ))
                                .child(choices)
                                .child(caption(
                                    "GitDesk lists the editors it finds on this computer in the file and repository menus. Open in editor and its shortcut use the one named above.",
                                    cx,
                                ))
                                .child(row().child(self.action(
                                    "open-editor",
                                    "Open repository in editor",
                                    false,
                                    self.repo.is_none() || self.editors.is_empty(),
                                    cx,
                                    |app, w, cx| {
                                        if let Some(root) = app.root() {
                                            app.launch_editor(None, root, w, cx);
                                        }
                                    },
                                ))),
                        ),
                        setting(
                            "Claude",
                            column()
                                .child(readable(
                                    "claude-key",
                                    if self.claude_key {
                                        "An Anthropic API key is saved in Git's credential helper."
                                    } else {
                                        "No API key is saved, so nothing here uses Claude."
                                    },
                                ))
                                .child(
                                    row()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(self.action(
                                            "claude-key-add",
                                            if self.claude_key {
                                                "Replace key…"
                                            } else {
                                                "Add API key…"
                                            },
                                            false,
                                            false,
                                            cx,
                                            |app, w, cx| app.open_form(Form::ClaudeKey, w, cx),
                                        ))
                                        .when(self.claude_key, |keys| {
                                            keys.child(self.action(
                                                "claude-key-remove",
                                                "Remove key",
                                                false,
                                                false,
                                                cx,
                                                |app, w, cx| app.forget_claude_key(w, cx),
                                            ))
                                        }),
                                )
                                .child(caption(
                                    "With a key, Claude can write a commit message from the staged changes and suggest how to resolve a conflicted file. Those changes, or that file, go to Anthropic when you ask and at no other time. Requests are billed to the key's account.",
                                    cx,
                                )),
                        ),
                        setting(
                            "Notifications",
                            column()
                                .child(readable(
                                    "notifications-state",
                                    if self.notifications {
                                        "GitDesk tells you when checks fail on your open pull requests, and when someone reviews them."
                                    } else {
                                        "Notifications are off."
                                    },
                                ))
                                .child(row().child(self.action(
                                    "notifications-toggle",
                                    if self.notifications { "Turn off notifications" } else { "Turn on notifications" },
                                    false,
                                    false,
                                    cx,
                                    |app, _, cx| app.set_notifications(!app.notifications, cx),
                                )))
                                .child(caption(
                                    "GitDesk looks every two minutes at the github.com repository open in it, while you are signed in. With GitDesk in front, the news goes to the status bar instead.",
                                    cx,
                                )),
                        ),
                        setting(
                            "GitHub links",
                            column()
                                .child(readable(
                                    "links-state",
                                    match self.links_caught {
                                        None => "Checking which program opens these links…",
                                        Some(true) => "GitDesk opens the Open with GitHub Desktop links on github.com.",
                                        Some(false) => "GitDesk does not open the Open with GitHub Desktop links on github.com.",
                                    },
                                ))
                                .child(row().child(match self.links_caught {
                                    Some(true) => self.action("links-release", "Stop opening them in GitDesk", false, false, cx, |app, _, cx| {
                                        app.set_links(false, cx)
                                    }),
                                    _ => self.action("links-catch", "Open them in GitDesk", false, self.links_caught.is_none(), cx, |app, _, cx| {
                                        app.set_links(true, cx)
                                    }),
                                }))
                                .child(caption(
                                    "A link to a repository you have opens it, and one to a repository you have not fills in the clone form. GitHub Desktop takes these links back each time it starts, and GitDesk takes them again each time it starts while this is on. Stopping hands them back to the program that had them before.",
                                    cx,
                                )),
                        ),
                        setting(
                            "Git LFS",
                            column().child(row().child(self.action(
                                "lfs-version",
                                "Check installation",
                                false,
                                self.repo.is_none(),
                                cx,
                                |app, w, cx| {
                                    app.external("Checking Git LFS…", w, cx, |root| {
                                        git::git(root, &["lfs", "version"])
                                    })
                                },
                            ))),
                        ),
                        setting(
                            "Repository folder",
                            column().child(row().child(self.action(
                                "folder",
                                "Open folder",
                                false,
                                self.repo.is_none(),
                                cx,
                                |app, w, cx| app.external("Opening folder…", w, cx, open_local),
                            ))),
                        ),
                    ],
                )
            }
        };
        div().flex().size_full().min_h_0().child(rail).child(
            scroller("settings-panel").min_w_0().child(
                column()
                    .w_full()
                    .max_w(px(820.))
                    .px_5()
                    .pt_3()
                    .pb_5()
                    .child(title(name, narrow))
                    .child(
                        column()
                            .mt_3()
                            .border_t_2()
                            .border_color(rule(cx))
                            .children(settings),
                    ),
            ),
        )
    }
}

impl Render for GitDesk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.want_rules(window, cx);
        if self.page == Page::Changes
            && let Some(repo) = self.repo.as_mut()
            && repo.files.filter(self.filter.read(cx).value().as_ref())
        {
            // A group must not keep rows the new filter hides.
            self.selected.clear();
            self.file_scroll
                .scroll_to_item_strict(0, ScrollStrategy::Top);
        }
        let welcome = self.wants_sign_in();
        let page = match (self.page, self.repo.as_ref()) {
            _ if welcome => self.welcome(cx),
            (Page::Repositories, _) => self.repositories(cx),
            (Page::Settings, _) => self.settings(window.viewport_size().width < scaled(990., cx), cx),
            (_, None) => empty(
                "Open a repository",
                "Use Open repository to select a Git working tree.",
                cx,
            ),
            (Page::Changes, Some(repo)) => self.changes(repo, window, cx),
            (Page::History, Some(repo)) => {
                self.history(repo, window.viewport_size().width < scaled(990., cx), cx)
            }
            (Page::Branches, Some(repo)) => {
                self.branches(repo, window.viewport_size().width < scaled(990., cx), cx)
            }
            (Page::PullRequests, Some(repo)) => {
                self.pulls(repo, window.viewport_size().width < scaled(990., cx), cx)
            }
        };
        // What Git last reported from a fetch, pull, push or clone that is still running.
        let transfer = self
            .busy
            .then(|| git::latest(&self.progress))
            .flatten();
        // The status bar is always there, so the window does not jump when a message arrives.
        let route = self.repo.as_ref().map(|repo| {
            if repo.upstream.is_empty() {
                "No upstream".to_owned()
            } else if repo.ahead == 0 && repo.behind == 0 {
                format!("{} · up to date", repo.upstream)
            } else {
                format!(
                    "{} · {} ahead · {} behind",
                    repo.upstream, repo.ahead, repo.behind
                )
            }
        });
        let footer = row()
            .px_4()
            .gap_3()
            .min_h(px(28.))
            .flex_shrink_0()
            .text_size(px(13.))
            .border_t_2()
            .border_color(rule(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_h(px(100.))
                    .id("status")
                    .overflow_y_scrollbar()
                    .h_auto()
                    .text_color(if self.error {
                        cx.theme().danger
                    } else {
                        cx.theme().foreground
                    })
                    .child(readable(
                        "status-message",
                        match &transfer {
                            Some(transfer) => format!("{} {}", self.status, transfer.text),
                            None => self.status.to_string(),
                        },
                    )),
            )
            .children(self.undo_offer().map(|what| {
                self.action("undo-move", format!("Undo {what}"), false, false, cx, |app, w, cx| {
                    app.undo_move(w, cx)
                })
                .small()
                    .h(px(22.))
            }))
            .children(self.transfer_meter(cx))
            // A fetch, pull, push or clone waits on the network for as long as it takes.
            .children(self.meter.is_some().then(|| {
                Button::new("cancel-transfer")
                    .label("Cancel")
                    // Named in full: a dialog on screen has a Cancel of its own.
                    .named("Cancel transfer")
                    .small()
                    .h(px(22.))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.background_executor()
                            .spawn(async { git::cancel() })
                            .detach()
                    }))
            }))
            .children(route.map(|route| {
                div()
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child(readable("status-route", route))
            }));
        let form = (self.page != Page::Repositories)
            .then(|| self.form_view(cx))
            .flatten();
        // Keys need a focused element inside the window to reach Tab and the shortcuts. When
        // the focused control has gone, the window itself takes focus.
        if window.focused(cx).is_none() {
            self.window_focus.focus(window, cx);
        }
        let mut layout = div()
            .id("window")
            .track_focus(&self.window_focus)
            .on_action(cx.listener(Self::fix_spelling))
            .on_drop(cx.listener(|app, dropped: &ExternalPaths, window, cx| {
                app.open_dropped(dropped.paths(), window, cx)
            }))
            .capture_any_mouse_down(|_, window, cx| {
                if cx.global::<KeyboardFocus>().0 {
                    cx.set_global(KeyboardFocus(false));
                    window.refresh();
                }
            })
            .relative()
            .flex()
            .size_full()
            .text_size(px(14.))
            .line_height(px(20.))
            .font_family(cx.theme().font_family.clone())
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .flex_1()
                    // Without it, one long unwrapped line makes the page wider than the window.
                    .min_w_0()
                    .min_h_0()
                    .when(self.repo.is_some() && !welcome, |rail| {
                        rail.child(self.rail(cx))
                    })
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(self.toolbar(window.viewport_size().width < scaled(1100., cx), cx))
                            .children(form)
                            .child(column().flex_1().min_h_0().overflow_hidden().child(page))
                            .child(footer),
                    ),
            );
        if self.show_repo_actions || self.menu.is_some() {
            layout = layout.on_key_down(cx.listener(|app, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    app.show_repo_actions = false;
                    app.close_menu(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        }
        if self.show_repo_actions {
            layout = layout.child(self.repository_actions(cx));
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
                                    step_focus(&scope, event.keystroke.modifiers.shift, w, cx);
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
                        .border_2()
                        .border_color(rule(cx))
                        .rounded(px(3.))
                        .bg(cx.theme().background)
                        .child(form),
                );
            let dialog = crate::accessibility::modal(dialog, self.form.as_ref().unwrap().title());
            layout = layout.child(dialog);
        }
        if let Some(confirm) = &self.confirm {
            let scope = self.confirm_focus.clone();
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
                        .id("confirm-dialog")
                        .track_focus(&scope)
                        .tab_group()
                        .tab_stop(false)
                        .capture_key_down(cx.listener(move |app, event: &KeyDownEvent, w, cx| {
                            match event.keystroke.key.as_str() {
                                "escape" => app.answer(false, w, cx),
                                "tab" => step_focus(&scope, event.keystroke.modifiers.shift, w, cx),
                                _ => return,
                            }
                            w.prevent_default();
                            cx.stop_propagation();
                        }))
                        .w(px(460.))
                        .max_w_full()
                        .border_2()
                        .border_color(rule(cx))
                        .rounded(px(3.))
                        .bg(cx.theme().background)
                        .p_5()
                        .gap_3()
                        .child(heading(confirm.message.clone()))
                        .child(caption(confirm.detail.clone(), cx).text_size(px(14.)).line_height(px(20.)))
                        .child(
                            row()
                                .flex_wrap()
                                .justify_end()
                                .pt_2()
                                .child(self.action(
                                    "confirm-cancel",
                                    "Cancel",
                                    false,
                                    false,
                                    cx,
                                    |app, w, cx| app.answer(false, w, cx),
                                ))
                                .children(confirm.other.as_ref().map(|(label, _)| {
                                    self.action("confirm-other", label.clone(), false, false, cx, |app, w, cx| {
                                        app.answer_other(w, cx)
                                    })
                                }))
                                .child(self.action(
                                    "confirm-accept",
                                    confirm.accept.clone(),
                                    true,
                                    false,
                                    cx,
                                    |app, w, cx| app.answer(true, w, cx),
                                )),
                        ),
                );
            layout = layout.child(crate::accessibility::modal(dialog, &confirm.message));
        }
        crate::accessibility::frame(layout)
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
        .arg(native(path))
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(String::new())
}

/// The path as the platform's own tools expect it. Git reports forward slashes on Windows.
fn native(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text.into_owned()
    }
}

/// Opens the containing folder with the file selected where the file manager supports it.
fn reveal_local(path: &Path) -> git::Result<String> {
    let directory = path.parent().unwrap_or(path);
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = git::process("explorer", directory);
        command.raw_arg(format!("/select,\"{}\"", native(path)));
        command
    };
    #[cfg(target_os = "macos")]
    let command = {
        let mut command = git::process("open", directory);
        command.arg("-R").arg(path);
        command
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let command = {
        let mut command = git::process("xdg-open", directory);
        command.arg(directory);
        command
    };
    let mut command = command;
    command.spawn().map_err(|error| error.to_string())?;
    Ok(String::new())
}

fn open_terminal(root: &Path) -> git::Result<String> {
    let candidates: &[(&str, &[&str])] = if cfg!(windows) {
        &[("wt", &["-d", "."]), ("cmd", &["/c", "start", "cmd"])]
    } else if cfg!(target_os = "macos") {
        &[("open", &["-a", "Terminal", "."])]
    } else {
        &[
            ("x-terminal-emulator", &[]),
            ("gnome-terminal", &[]),
            ("konsole", &[]),
            ("xfce4-terminal", &[]),
            ("kitty", &[]),
            ("alacritty", &[]),
            ("xterm", &[]),
        ]
    };
    for (program, args) in candidates {
        if git::process(program, root).args(*args).spawn().is_ok() {
            return Ok(String::new());
        }
    }
    Err("No terminal application was found.".into())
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
    /// What the line is written in, when it is a line of a file GitDesk can colour.
    language: Option<&'static syntax::Language>,
    /// What the old and the new file have open as the line starts: a comment or a string.
    open: [syntax::Open; 2],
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
        let mut language = None;
        let mut files = 0;
        // What the old and the new file have open at the start of the next line.
        let mut sides = [syntax::Open::Code; 2];
        for (i, line) in preview.text.split_inclusive('\n').enumerate() {
            if i == git::PREVIEW_LINES {
                index.truncated = true;
                break;
            }
            if line.starts_with("diff --git ") {
                files += 1;
                current = None;
            }
            if line.starts_with("diff --") {
                // The line ends with the file's name, and only the end of a name is read.
                language = syntax::language(line.trim_end().trim_end_matches('"'));
            }
            if line.starts_with("@@ ") && files > 0 {
                current = Some(index.hunks.len());
                index.hunks.push(i..i + 1);
                (old, new) = git::hunk_numbers(line);
                sides = preview.starts.get(index.hunks.len() - 1).copied().unwrap_or_default();
            }
            let a = (current.is_some() && line.starts_with([' ', '-'])).then_some(old);
            let b = (current.is_some() && line.starts_with([' ', '+'])).then_some(new);
            old = old.saturating_add(a.is_some() as u32);
            new = new.saturating_add(b.is_some() as u32);
            if let Some(h) = current {
                index.hunks[h].end = i + 1;
            }
            let open = sides;
            if let Some(language) = current.and(language).filter(|language| language.spans_lines()) {
                let code = line.get(1..).unwrap_or_default().trim_end_matches(['\r', '\n']);
                for (side, on) in [a.is_some(), b.is_some()].into_iter().enumerate() {
                    if on {
                        syntax::tokens(code, language, &mut sides[side]);
                    }
                }
            }
            index.lines.push(PatchLine {
                bytes: offset..offset + line.len(),
                hunk: current,
                language: current.and(language),
                open,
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
                    .map(|n| ListState::new(n, ListAlignment::Top, gpui::px(64.))),
            );
        }
        index
    }

    fn stage_patch(&self, text: &str, h: usize, offset: Option<usize>, discard: bool) -> Option<String> {
        let range = self.hunks.get(h)?;
        if !self.single_file || (self.truncated && h + 1 == self.hunks.len()) {
            return None;
        }
        let header = &text[..self.lines[self.hunks[0].start].bytes.start];
        let hunk = &text[self.lines[range.start].bytes.start..self.lines[range.end - 1].bytes.end];
        match offset {
            Some(i) => git::line_patch(header, hunk, i, discard),
            None => Some(format!("{header}{hunk}")),
        }
    }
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
    fn two_pictures_are_compared_pixel_by_pixel() {
        use ::image::{ImageFormat, Rgba, RgbaImage};
        let png = |picture: RgbaImage| {
            let mut bytes = Vec::new();
            picture.write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
            bytes
        };
        // The new picture is a pixel wider, and its first pixel turned from red to yellow.
        let before = png(RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255])));
        let mut wider = RgbaImage::from_pixel(3, 1, Rgba([255, 0, 0, 255]));
        wider.put_pixel(0, 0, Rgba([255, 255, 0, 255]));
        let after = png(wider);
        assert_eq!(super::dimensions(&after), Some((3, 1)));
        let difference = super::difference(&before, &after).unwrap();
        let read = ::image::load_from_memory(&difference.bytes).unwrap().to_rgba8();
        assert_eq!(read.dimensions(), (3, 1));
        assert_eq!(read.get_pixel(0, 0), &Rgba([0, 255, 0, 255]));
        assert_eq!(read.get_pixel(1, 0), &Rgba([0, 0, 0, 255]));
        // Where only the new picture is, all of it differs.
        assert_eq!(read.get_pixel(2, 0), &Rgba([255, 0, 0, 255]));
        assert!(super::difference(b"not a picture", &after).is_none());
    }

    #[test]
    fn only_complete_hunks_can_stage_from_a_limited_preview() {
        let header = "diff --git a/x b/x\n--- a/x\n+++ b/x\n";
        let first = "@@ -1,2 +1,3 @@\n a\n+added\n b\n";
        let partial = "@@ -20,1 +21,4 @@\n x\n+one\n";
        let preview = Preview {
            text: format!("{header}{first}{partial}"),
            truncated: true,
            images: None,
            starts: Vec::new(),
        };
        let index = PatchIndex::new(&preview);
        assert_eq!(
            index.stage_patch(&preview.text, 0, None, false),
            Some(format!("{header}{first}"))
        );
        assert!(index.stage_patch(&preview.text, 0, Some(1), false).is_some());
        assert!(index.stage_patch(&preview.text, 1, None, false).is_none());
        assert!(index.stage_patch(&preview.text, 1, Some(1), false).is_none());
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
    diff_row_pair(line, gutters, None, None, syntax::Open::Code, cx)
}

fn diff_row_pair(
    line: String,
    gutters: &[Option<u32>],
    paired: Option<&str>,
    language: Option<&syntax::Language>,
    mut open: syntax::Open,
    cx: &App,
) -> Div {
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
    let (bg, sign) = diff_colors(prefix, cx);
    let number = |value: Option<u32>| {
        div()
            .w(px(43.))
            .flex_shrink_0()
            .text_right()
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground)
            .child(value.map(|value| value.to_string()).unwrap_or_default())
    };
    // Past the sign, the line is code.
    let dark = usize::from(cx.theme().is_dark());
    let code = language
        .filter(|_| matches!(prefix, ' ' | '+' | '-'))
        .and_then(|language| Some(syntax::tokens(line.get(1..)?, language, &mut open)))
        .unwrap_or_default()
        .into_iter()
        .map(|(range, token)| {
            let color = match token {
                syntax::Token::Comment => cx.theme().muted_foreground,
                syntax::Token::String => rgb(STRING[dark]).into(),
                syntax::Token::Number => rgb(NUMBER[dark]).into(),
                syntax::Token::Keyword => rgb(KEYWORD[dark]).into(),
                syntax::Token::Type => rgb(TYPE[dark]).into(),
                syntax::Token::Function => rgb(FUNCTION[dark]).into(),
                syntax::Token::Operator => rgb(OPERATOR[dark]).into(),
            };
            (range.start + 1..range.end + 1, HighlightStyle::color(color))
        })
        .collect::<Vec<_>>();
    let line: SharedString = line.into();
    // The sign carries the colour of the change; the code keeps its own.
    let marked = matches!(prefix, '+' | '-').then(|| {
        (
            0..1,
            HighlightStyle {
                color: Some(sign),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
        )
    });
    let changed = marked.into_iter().chain(highlight.into_iter().map(|range| {
        (
            range,
            HighlightStyle {
                background_color: Some(sign.opacity(0.26)),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
        )
    }));
    let content =
        StyledText::new(line.clone()).with_highlights(combine_highlights(changed, code));
    let content =
        crate::accessibility::label(content, format!("diff-line-{gutters:?}").into(), line);
    row()
        .gap_2()
        .px_2()
        .min_h(px(CODE_ROW))
        .text_size(px(CODE_SIZE))
        .line_height(px(CODE_ROW))
        .bg(bg)
        .text_color(if prefix == '@' {
            cx.theme().muted_foreground
        } else {
            cx.theme().foreground
        })
        .children(gutters.iter().copied().map(number))
        .child(div().min_w_0().flex_1().child(content))
}
