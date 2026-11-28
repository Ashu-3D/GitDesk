use gpui::{Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};

use crate::Page;

pub fn mark() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let point = |(x, y)| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            let shapes = [
                (
                    &[
                        (1., 18.),
                        (1., 8.),
                        (8., 1.),
                        (18., 1.),
                        (21., 4.),
                        (13., 12.),
                        (10., 12.),
                        (3., 19.),
                    ][..],
                    0x0cb0a9,
                ),
                (
                    &[
                        (23., 6.),
                        (23., 16.),
                        (16., 23.),
                        (6., 23.),
                        (3., 20.),
                        (11., 12.),
                        (14., 12.),
                        (21., 5.),
                    ][..],
                    0x099391,
                ),
            ];
            for (shape, color) in shapes {
                let mut path = PathBuilder::fill();
                path.add_polygon(&shape.iter().copied().map(point).collect::<Vec<_>>(), true);
                if let Ok(path) = path.build() {
                    window.paint_path(path, gpui::rgb(color));
                }
            }
        },
    )
    .size(px(24.))
    .flex_shrink_0()
}

pub fn navigation(page: Page, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let position = |(x, y)| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            let mut path = PathBuilder::stroke(px(1.7));
            let mut polyline = |points: &[(f32, f32)], closed: bool| {
                path.add_polygon(
                    &points.iter().copied().map(position).collect::<Vec<_>>(),
                    closed,
                );
            };
            match page {
                Page::Repositories => polyline(
                    &[
                        (2., 5.),
                        (8., 5.),
                        (10., 7.),
                        (20., 7.),
                        (20., 18.),
                        (2., 18.),
                    ],
                    true,
                ),
                Page::Changes => {
                    polyline(&[(2., 4.), (20., 4.), (20., 18.), (2., 18.)], true);
                    polyline(&[(9., 4.), (9., 18.)], false);
                    polyline(&[(12., 8.), (17., 8.)], false);
                    polyline(&[(12., 12.), (16., 12.)], false);
                }
                Page::Branches => {
                    polyline(&[(5., 7.), (5., 15.)], false);
                    polyline(&[(7., 14.), (12., 14.), (16., 10.), (16., 8.)], false);
                }
                Page::History => polyline(&[(11., 5.), (11., 11.), (15., 13.)], false),
                Page::PullRequests => {
                    polyline(&[(5., 7.), (5., 15.)], false);
                    polyline(&[(12., 4.), (16., 4.), (19., 7.), (19., 15.)], false);
                    polyline(&[(13., 1.), (10., 4.), (13., 7.)], false);
                }
                Page::Settings => {
                    let teeth = (0..32)
                        .map(|i| {
                            let a = i as f32 * std::f32::consts::TAU / 32.;
                            let radius = if i % 4 < 2 { 9.8 } else { 8. };
                            (11. + a.cos() * radius, 11. + a.sin() * radius)
                        })
                        .collect::<Vec<_>>();
                    polyline(&teeth, true);
                }
            }
            let circles: &[(f32, f32, f32)] = match page {
                Page::Repositories => &[],
                Page::Changes => &[],
                Page::Branches => &[(5., 4.5, 2.2), (5., 17.5, 2.2), (16., 5.5, 2.2)],
                Page::History => &[(11., 11., 9.)],
                Page::PullRequests => &[(5., 4.5, 2.2), (5., 17.5, 2.2), (19., 17.5, 2.2)],
                Page::Settings => &[(11., 11., 3.5)],
            };
            for &(x, y, r) in circles {
                let circle = (0..24)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::TAU / 24.;
                        (x + angle.cos() * r, y + angle.sin() * r)
                    })
                    .collect::<Vec<_>>();
                polyline(&circle, true);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(22.))
    .flex_shrink_0()
}

pub fn search(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let position = |x, y| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            let circle = (0..24)
                .map(|i| {
                    let angle = i as f32 * std::f32::consts::TAU / 24.;
                    position(8. + angle.cos() * 5., 8. + angle.sin() * 5.)
                })
                .collect::<Vec<_>>();
            let mut path = PathBuilder::stroke(px(1.6));
            path.add_polygon(&circle, true);
            path.add_polygon(&[position(11.7, 11.7), position(16., 16.)], false);
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(19.))
    .flex_shrink_0()
}

#[derive(Clone, Copy)]
pub enum Glyph {
    Repository,
    Fetch,
    Pull,
    Push,
    Check,
    Account,
    Settings,
    Terminal,
    Monitor,
}

pub fn glyph(symbol: Glyph, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let at = |&(x, y): &(f32, f32)| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            let mut path = PathBuilder::stroke(px(1.6));
            let strokes: &[&[(f32, f32)]] = match symbol {
                Glyph::Repository => &[
                    &[(3., 2.), (14., 2.), (14., 16.), (3., 16.), (3., 2.)],
                    &[(3., 12.), (14., 12.)],
                    &[(6., 5.), (10., 5.)],
                ],
                Glyph::Fetch => &[
                    &[
                        (15., 7.),
                        (13., 4.),
                        (10., 2.5),
                        (7., 2.5),
                        (4., 4.),
                        (2.5, 7.),
                    ],
                    &[(15., 2.), (15., 7.), (10., 7.)],
                    &[
                        (3., 11.),
                        (5., 14.),
                        (8., 15.5),
                        (11., 15.5),
                        (14., 14.),
                        (15.5, 11.),
                    ],
                    &[(3., 16.), (3., 11.), (8., 11.)],
                ],
                Glyph::Pull => &[
                    &[(9., 2.), (9., 12.)],
                    &[(4., 7.), (9., 12.), (14., 7.)],
                    &[(2., 16.), (16., 16.)],
                ],
                Glyph::Push => &[
                    &[(9., 13.), (9., 3.)],
                    &[(4., 8.), (9., 3.), (14., 8.)],
                    &[(2., 16.), (16., 16.)],
                ],
                Glyph::Check => &[&[(3., 9.), (7., 13.), (15., 5.)]],
                Glyph::Account => &[
                    &[
                        (5.5, 6.),
                        (6., 3.5),
                        (9., 2.),
                        (12., 3.5),
                        (12.5, 6.),
                        (11., 8.5),
                        (7., 8.5),
                        (5.5, 6.),
                    ],
                    &[
                        (2., 16.),
                        (2.5, 13.),
                        (5., 11.),
                        (13., 11.),
                        (15.5, 13.),
                        (16., 16.),
                    ],
                ],
                Glyph::Settings => &[
                    &[(5., 5.), (1.5, 9.), (5., 13.)],
                    &[(13., 5.), (16.5, 9.), (13., 13.)],
                    &[(10.5, 3.), (7.5, 15.)],
                ],
                Glyph::Terminal => &[
                    &[(2., 3.), (16., 3.), (16., 15.), (2., 15.), (2., 3.)],
                    &[(5., 6.), (8., 9.), (5., 12.)],
                    &[(10., 12.), (13., 12.)],
                ],
                Glyph::Monitor => &[
                    &[(1., 2.), (17., 2.), (17., 13.), (1., 13.), (1., 2.)],
                    &[(9., 13.), (9., 16.)],
                    &[(5., 16.), (13., 16.)],
                ],
            };
            for stroke in strokes {
                path.add_polygon(&stroke.iter().map(at).collect::<Vec<_>>(), false);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(18.))
    .flex_shrink_0()
}
