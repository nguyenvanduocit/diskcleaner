//! Shared finishes for Disk Scout's controls and file artwork.
use super::*;
use gui::style::{Calc, LinearGradient, Stop, StopColor};

pub(super) fn gradient<const N: usize>(angle: f32, colors: [(f32, u32); N]) -> LinearGradient {
    LinearGradient::new(
        angle,
        colors
            .map(|(at, color)| Stop {
                at: Calc::fraction(at),
                color: StopColor::Color(hex(color)),
            })
            .into(),
    )
}

/// Make a gradient from two colors already mixed in a perceptual color space.
pub(super) fn wash(angle: f32, from: Color, to: Color) -> LinearGradient {
    LinearGradient::new(
        angle,
        [(0., from), (1., to)]
            .map(|(at, color)| Stop {
                at: Calc::fraction(at),
                color: StopColor::Color(color),
            })
            .into(),
    )
}

pub(super) fn panel() -> LinearGradient {
    gradient(154., [(0., 0x2b324c), (0.40, 0x222a41), (1., 0x171e32)])
}

pub(super) fn iris() -> LinearGradient {
    gradient(
        132.,
        [
            (0., 0xa690ff),
            (0.28, 0x8768f5),
            (0.72, 0x7050df),
            (1., 0x5945c7),
        ],
    )
}

pub(super) fn button<M>(
    variant: impl gui::value::IntoValue<ButtonVariant, M>,
    size: ButtonSize,
) -> shadcn::button::Button {
    let button = shadcn::button(variant, size);
    let input = button.interaction();
    button
        .duration_ms(150.)
        .ease(gui::motion::Easing::DECELERATE)
        .scale(move || {
            if input.pressed() && !input.disabled() {
                0.95
            } else {
                1.0
            }
        })
        .translate_y(move || {
            Calc::px(
                if input.hovered() && !input.pressed() && !input.disabled() {
                    -2.
                } else {
                    0.
                },
            )
        })
}

pub(super) fn nav(active: impl Fn() -> bool + 'static) -> gui::Div {
    let active = gui::Computed::new(active);
    flex_row()
        .with_interaction(move |node, input| {
            node.transition(gui::motion::Properties::DEFAULT)
                .duration_ms(160.)
                .translate_x(move || {
                    Calc::px(if input.hovered() && !active.get() {
                        3.
                    } else {
                        0.
                    })
                })
                .background(move || {
                    if input.hovered() {
                        hex(0x33334d)
                    } else {
                        Color::TRANSPARENT
                    }
                })
        })
        .border(1.)
        .border_color(move || {
            if active.get() {
                hex(0x766ab1)
            } else {
                Color::TRANSPARENT
            }
        })
        .background_image(move || {
            active.get().then(|| {
                gui::style::BackgroundImage::new(gradient(
                    107.,
                    [(0., 0x574b89), (0.58, 0x504485), (1., 0x423a76)],
                ))
            })
        })
}

pub(super) fn selection(mut values: impl Iterator<Item = bool>) -> CheckedState {
    let Some(first) = values.next() else {
        return CheckedState::Unchecked;
    };
    if values.any(|v| v != first) {
        CheckedState::Indeterminate
    } else {
        first.into()
    }
}

/// The shadcn primitive owns focus, disabled state, mouse and Space activation.
pub(super) fn check(read: impl Fn() -> CheckedState + 'static) -> shadcn::checkbox::Checkbox {
    let value = gui::Computed::new(read);
    shadcn::checkbox()
        .checked(move || value.get())
        .class(move |n| {
            n.with_interaction(|node, input| {
                node.transition(gui::motion::Properties::DEFAULT)
                    .duration_ms(140.)
                    .ease(gui::motion::Easing::DECELERATE)
                    .scale(move || {
                        if input.disabled() {
                            1.
                        } else if input.pressed() {
                            0.86
                        } else if input.hovered() {
                            1.09
                        } else {
                            1.
                        }
                    })
            })
            .size(20.)
            .radius(5.)
            .border(1.)
            .border_color(move || {
                hex(if value.get().shows_indicator() {
                    0xae98ff
                } else {
                    0x707a94
                })
            })
            .background(hex(0x7658d8))
            .background_image(move || match value.get() {
                CheckedState::Checked => gui::style::BackgroundImage::new(iris()),
                CheckedState::Unchecked => gradient(165., [(0., 0x2b344c), (1., 0x1a2235)]).into(),
                CheckedState::Indeterminate => {
                    gui::style::BackgroundImage::new(wash(0., Color::WHITE, Color::WHITE))
                        .size([Calc::px(10.), Calc::px(2.)])
                        .position([Calc::fraction(0.5); 2])
                }
            })
            .text_color(move || {
                if value.get() == CheckedState::Indeterminate {
                    Color::TRANSPARENT
                } else {
                    hex(0xffffff)
                }
            })
        })
}

pub(super) static APPS: gui::SvgIcon = gui::SvgIcon::new(
    "app-grid",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="7" height="7" rx="2"/><rect x="14" y="3" width="7" height="7" rx="2"/><rect x="3" y="14" width="7" height="7" rx="2"/><rect x="14" y="14" width="7" height="7" rx="2"/></svg>"#,
);
pub(super) static MOVIE: gui::SvgIcon = gui::SvgIcon::new(
    "movie",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="2.5" y="5" width="19" height="14" rx="2.5"/><path d="M6.5 5v14m11-14v14M3 10h3m-3 4h3m12-4h3m-3 4h3"/></svg>"#,
);
pub(super) static PLAY: gui::SvgIcon = gui::SvgIcon::new(
    "start-scan",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="M6 3.5 21 12 6 20.5Z"/></svg>"#,
);

/// Small file silhouettes are filled and two-tone so they stay identifiable in a dense list.
pub(super) fn file_icon(kind: &str, size: f32) -> Element {
    let s = size / 24.;
    let polygon = |points: &[(f32, f32)]| {
        let mut path = gui::Path::builder().move_to(points[0].0 * s, points[0].1 * s);
        for &(x, y) in &points[1..] {
            path = path.line_to(x * s, y * s);
        }
        path.close()
    };
    let fill = |path: gui::Path, a: u32, b: u32| {
        gui::Figure::new(
            path,
            gui::PathStyle::fill(gui::scene::Gradient::Linear {
                start: (size * 0.20, 0.),
                end: (size * 0.78, size),
                stops: [(0., hex(a)), (1., hex(b))].into(),
            }),
        )
    };
    let rect = |x: f32, y: f32, w: f32, h: f32, c: u32| {
        polygon(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]).fill(hex(c))
    };
    let mut figures = Vec::new();
    match kind {
        "Videos" => {
            let body = gui::Path::builder()
                .move_to(2. * s, 8. * s)
                .line_to(22. * s, 8. * s)
                .line_to(22. * s, 19. * s)
                .quad_to(22. * s, 21. * s, 20. * s, 21. * s)
                .line_to(4. * s, 21. * s)
                .quad_to(2. * s, 21. * s, 2. * s, 19. * s)
                .close()
                .build();
            figures.push(fill(body, 0xf9adfa, 0xa35bd9));
            figures.push(fill(
                polygon(&[(1.5, 6.), (21., 2.), (22., 6.5), (2.5, 10.5)]).build(),
                0xf6dbfc,
                0xbd87e4,
            ));
            for x in [5., 11., 17.] {
                let y = 9.8 - x * 0.205;
                figures.push(
                    polygon(&[
                        (x, y),
                        (x + 2.4, y - 0.5),
                        (x + 4., y - 4.6),
                        (x + 1.7, y - 4.1),
                    ])
                    .fill(hex(0x654780)),
                );
            }
            figures.push(polygon(&[(10., 11.), (16., 14.4), (10., 18.)]).fill(hex(0x482954)));
        }
        "Photos" => {
            let frame = gui::Path::builder()
                .move_to(4. * s, 3. * s)
                .line_to(20. * s, 3. * s)
                .quad_to(22. * s, 3. * s, 22. * s, 5. * s)
                .line_to(22. * s, 19. * s)
                .quad_to(22. * s, 21. * s, 20. * s, 21. * s)
                .line_to(4. * s, 21. * s)
                .quad_to(2. * s, 21. * s, 2. * s, 19. * s)
                .line_to(2. * s, 5. * s)
                .quad_to(2. * s, 3. * s, 4. * s, 3. * s)
                .close()
                .build();
            figures.push(fill(frame, 0xffe3a1, 0xed9c4c));
            figures.push(gui::Path::circle(8. * s, 8. * s, 2. * s).fill(hex(0xfffaf0)));
            figures.push(
                polygon(&[
                    (3.8, 17.6),
                    (9., 12.),
                    (12., 14.6),
                    (16.4, 9.4),
                    (20.2, 13.4),
                    (20.2, 18.8),
                    (3.8, 18.8),
                ])
                .fill(hex(0x9c583e)),
            );
        }
        "Apps" => {
            for (x, y, light, dark) in [
                (2.5, 2.5, 0x93eaff, 0x469cdb),
                (13., 2.5, 0xaea1ff, 0x716ada),
                (2.5, 13., 0x83dcd3, 0x349da9),
                (13., 13., 0x8bbcff, 0x517fd3),
            ] {
                let tile = gui::Path::rounded_rect(
                    gui::Bounds {
                        x: x * s,
                        y: y * s,
                        width: 8.5 * s,
                        height: 8.5 * s,
                    },
                    gui::style::Corners::all(2.2 * s),
                );
                figures.push(fill(tile.build(), light, dark));
            }
        }
        "Games" => {
            let pad = gui::Path::builder()
                .move_to(6. * s, 5. * s)
                .quad_to(3. * s, 5. * s, 2. * s, 11. * s)
                .quad_to(-0.5 * s, 23. * s, 6. * s, 18. * s)
                .line_to(9. * s, 15. * s)
                .line_to(15. * s, 15. * s)
                .line_to(18. * s, 18. * s)
                .quad_to(24.5 * s, 23. * s, 22. * s, 11. * s)
                .quad_to(21. * s, 5. * s, 18. * s, 5. * s)
                .close()
                .build();
            figures.push(fill(pad, 0xffacce, 0xde63a8));
            figures.push(rect(4.5, 9.5, 6., 1.7, 0x71305d));
            figures.push(rect(6.6, 7.4, 1.7, 6., 0x71305d));
            for (x, y) in [(16., 11.), (18.5, 8.5)] {
                figures.push(gui::Path::circle(x * s, y * s, 1.2 * s).fill(hex(0x71305d)));
            }
        }
        "Folders" => {
            let tab = gui::Path::builder()
                .move_to(2. * s, 18. * s)
                .line_to(2. * s, 5. * s)
                .quad_to(2. * s, 3. * s, 4. * s, 3. * s)
                .line_to(9. * s, 3. * s)
                .line_to(12. * s, 6. * s)
                .line_to(20. * s, 6. * s)
                .quad_to(22. * s, 6. * s, 22. * s, 8. * s)
                .line_to(22. * s, 18. * s)
                .close()
                .build();
            figures.push(fill(tab, 0xbdeaff, 0x3979b8));
            let front = gui::Path::rounded_rect(
                gui::Bounds {
                    x: 1.5 * s,
                    y: 8. * s,
                    width: 21. * s,
                    height: 13. * s,
                },
                gui::style::Corners::all(2.3 * s),
            );
            figures.push(fill(front.build(), 0x82ddff, 0x528fe3));
        }
        "Installers" => {
            figures.push(fill(
                polygon(&[(12., 1.7), (22., 7.), (12., 12.6), (2., 7.)]).build(),
                0x9de6ff,
                0x55b8ed,
            ));
            figures.push(fill(
                polygon(&[(2., 8.5), (11.3, 13.6), (11.3, 23.), (2., 17.7)]).build(),
                0x459bcf,
                0x3762bc,
            ));
            figures.push(fill(
                polygon(&[(12.7, 13.6), (22., 8.5), (22., 17.7), (12.7, 23.)]).build(),
                0x68d9ed,
                0x518bd9,
            ));
        }
        _ => {
            let (top, bottom, fold, detail) = match kind {
                "Archives" => (0xffdb7d, 0xe7a138, 0xffedb5, 0x8a5627),
                "Documents" => (0xa6d7ff, 0x5687d9, 0xd4eaff, 0x294d88),
                _ => (0xcbd7ef, 0x8b9cbb, 0xe7edf8, 0x485977),
            };
            let page = gui::Path::builder()
                .move_to(5. * s, 2. * s)
                .line_to(14. * s, 2. * s)
                .line_to(20.5 * s, 8.5 * s)
                .line_to(20.5 * s, 20. * s)
                .quad_to(20.5 * s, 22. * s, 18.5 * s, 22. * s)
                .line_to(5. * s, 22. * s)
                .quad_to(3. * s, 22. * s, 3. * s, 20. * s)
                .line_to(3. * s, 4. * s)
                .quad_to(3. * s, 2. * s, 5. * s, 2. * s)
                .close()
                .build();
            figures.push(fill(page, top, bottom));
            figures.push(polygon(&[(14., 2.), (20.5, 8.5), (14., 8.5)]).fill(hex(fold)));
            if kind == "Archives" {
                for i in 0..5 {
                    figures.push(rect(
                        8. + (i % 2) as f32 * 1.8,
                        3. + 1.8 * i as f32,
                        2.,
                        1.9,
                        detail,
                    ));
                }
                figures.push(rect(8., 13., 3.9, 4., detail));
            } else {
                for (y, w) in [(12., 9.), (15.5, 6.)] {
                    figures.push(rect(7., y, w, 1.5, detail));
                }
            }
        }
    }
    gui::figures(figures)
        .width(size)
        .height(size)
        .flex_shrink(0.)
        .pass_through()
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_checkbox_paints_a_centered_dash_and_toggles_with_space() {
        let mut scene = gui::Scenario::measuring(
            || {
                shadcn::install(
                    shadcn::theme::ThemeSpec::default()
                        .theme()
                        .scheme(shadcn::Scheme::Dark),
                    shadcn::VEGA,
                );
                let val = Signal::new(CheckedState::Indeterminate);
                flex_column()
                    .align_items(Align::Start)
                    .padding(8.)
                    .child(check(move || val.get()).on_change(move |on: bool| val.set(on.into())))
                    .child(live(move || format!("{:?}", val.get()), 14.))
                    .into_element()
            },
            120,
            70,
            1.,
        )
        .unwrap();
        scene.settle().unwrap();
        let pixels = scene.shot(false).unwrap();
        let is_white = |x, y| {
            pixels
                .straight(x, y)
                .is_some_and(|[r, g, b, _]| r > 224 && g > 224 && b > 224)
        };
        assert!(
            (14..22).all(|x| is_white(x, 17)),
            "mixed selection should paint a white dash across the center"
        );
        assert!(!is_white(10, 17) && !is_white(25, 17));
        scene.press(gui::NamedKey::Tab, gui::Modifiers::default());
        scene.press(gui::NamedKey::Space, gui::Modifiers::default());
        scene.settle().unwrap();
        scene.locate("Checked").unwrap();
        scene.press(gui::NamedKey::Space, gui::Modifiers::default());
        scene.settle().unwrap();
        scene.locate("Unchecked").unwrap();
    }
}
