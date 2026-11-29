use crate::{
    controls::{OneLine, readable},
    git::Commit,
};
use gpui::{prelude::*, *};
use gpui_component::ActiveTheme;

// The Git log is newest first and topologically ordered. Draw an edge only
// when both its actual parent and child are inside the displayed window.
fn layout(commits: &[Commit]) -> (Vec<bool>, Vec<(usize, usize)>) {
    let mut tip_lane = vec![false; commits.len()];
    if !commits.is_empty() {
        tip_lane[0] = true;
    }
    let mut edges = Vec::new();
    for (child, commit) in commits.iter().enumerate() {
        for (order, parent) in commit.parents.iter().enumerate() {
            if let Some(index) = commits.iter().position(|entry| &entry.id == parent) {
                if order == 0 && tip_lane[child] {
                    tip_lane[index] = true;
                }
                edges.push((child, index));
            }
        }
    }
    (tip_lane, edges)
}

pub fn strip(commits: &[Commit], branch: &str, compact: bool, cx: &App) -> Div {
    let commits = &commits[..commits.len().min(if compact { 3 } else { 5 })];
    let ink = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    // Every length follows the text size, as the rest of the window does.
    let scale = cx.theme().font_size / px(crate::BASE_TEXT);
    let s = move |length: f32| px(length * scale);
    // This branch is drawn in the ink; a side branch that merged in is the quieter line.
    let head = ink;
    let side = muted;
    let title = div()
        .flex()
        .flex_col()
        .min_w_0()
        .max_w(s(if compact { 130. } else { 205. }))
        .child(
            div()
                .text_size(s(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(readable("branch-path-heading", "Branch path")),
        )
        .child(
            div()
                .one_line()
                .text_size(s(12.))
                .text_color(muted)
                .child(readable("branch-path-name", branch.to_owned())),
        );
    let strip = div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_1()
        .rounded(s(3.))
        .bg(cx.theme().secondary)
        .text_color(ink)
        .child(title);
    if commits.is_empty() {
        return strip.child(
            div()
                .text_sm()
                .text_color(muted)
                .child(readable("branch-path-empty", "No commits yet")),
        );
    }
    let (lanes, edges) = layout(commits);
    let count = commits.len();
    let chart = canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let position = |i: usize| {
                point(
                    b.origin.x + b.size.width * ((count - i) as f32 - 0.5) / count as f32,
                    b.origin.y + s(if lanes[i] { 9. } else { 20. }),
                )
            };
            for &(child, parent) in &edges {
                let from = position(parent);
                let to = position(child);
                let mut p = PathBuilder::stroke(s(2.));
                let mid = from.x + (to.x - from.x) * 0.46;
                p.add_polygon(
                    &[
                        from,
                        point(mid, from.y),
                        point(mid + (to.x - from.x) * 0.16, to.y),
                        to,
                    ],
                    false,
                );
                if let Ok(path) = p.build() {
                    w.paint_path(
                        path,
                        if lanes[parent] && lanes[child] {
                            head
                        } else {
                            side
                        },
                    );
                }
            }
            for i in 0..count {
                let center = position(i);
                let radius = if i == 0 { 4.5 } else { 3.25 };
                let mut p = PathBuilder::fill();
                let circle = (0..20)
                    .map(|n| {
                        let a = std::f32::consts::TAU * n as f32 / 20.;
                        point(
                            center.x + s(radius * a.cos()),
                            center.y + s(radius * a.sin()),
                        )
                    })
                    .collect::<Vec<_>>();
                p.add_polygon(&circle, true);
                if let Ok(path) = p.build() {
                    w.paint_path(path, if lanes[i] { head } else { side });
                }
            }
        },
    )
    .w_full()
    .h(s(25.));
    let labels = div()
        .flex()
        .w_full()
        .children(commits.iter().enumerate().rev().map(|(i, commit)| {
            let label = if i == 0 {
                format!("HEAD · {}", commit.short)
            } else {
                commit.short.clone()
            };
            div()
                .flex_1()
                .min_w_0()
                .one_line()
                .text_center()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(s(11.))
                .text_color(if i == 0 { ink } else { muted })
                .child(readable(format!("branch-node-{}", commit.id), label))
        }));
    strip.child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(chart)
            .child(labels),
    )
}

#[cfg(test)]
mod tests {
    use super::{Commit, layout};
    #[test]
    fn draws_real_merge_edges_and_omits_parents_outside_window() {
        let commit = |id: &str, parents: &[&str]| Commit {
            id: id.into(),
            short: id.into(),
            author: String::new(),
            date: String::new(),
            subject: String::new(),
            parents: parents.iter().map(|s| s.to_string()).collect(),
        };
        let graph = [
            commit("merge", &["local", "side"]),
            commit("side", &["base"]),
            commit("local", &["base"]),
            commit("base", &["older"]),
        ];
        let (main, edges) = layout(&graph);
        assert_eq!(main, [true, false, true, true]);
        assert_eq!(edges, [(0, 2), (0, 1), (1, 3), (2, 3)]);
        assert_eq!(layout(&[]), (Vec::new(), Vec::new()));
    }
}
