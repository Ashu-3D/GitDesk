use gpui::{Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};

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
    Fetch,
    Pull,
    Push,
    Check,
    Chevron,
}

/// Rail icons: real vector marks from the embedded Lucide set, by asset path. Each draws with
/// the color handed in, so hover and selection restyle them freely.
pub fn rail_icon(path: &'static str, color: Hsla, size: f32) -> impl IntoElement {
    gpui::svg()
        .path(path)
        .flex_shrink_0()
        .text_color(color)
        .size(px(size))
}

pub fn glyph(symbol: Glyph, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let at = |&(x, y): &(f32, f32)| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            let mut path = PathBuilder::stroke(px(1.6));
            let strokes: &[&[(f32, f32)]] = match symbol {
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
                Glyph::Chevron => &[&[(5., 7.), (9., 11.), (13., 7.)]],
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
