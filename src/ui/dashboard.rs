//! The overview uses the volume measurement for the capacity bar and the cleanup
//! scan for the two-ring map. Outer arcs subdivide each group by item allocation.
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

use super::files::Page;
use crate::inventory::{self, NAMES};
use gui::style::{Calc, LinearGradient, Stop, StopColor};

const COLORS: [u32; 8] = [
    0x7546de, 0x2385cc, 0x4cb354, 0xdba51d, 0xe97827, 0xb93483, 0x8964dc, 0x45889a,
];
static VIDEO: gui::SvgIcon = gui::SvgIcon::new(
    "video",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="5" width="15" height="14" rx="3"/><path d="m17 10 5-3v10l-5-3z"/></svg>"#,
);
static GAME: gui::SvgIcon = gui::SvgIcon::new(
    "game",
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M7 5h10c3 0 5 8 5 12s-4 3-7-1H9c-3 4-7 5-7 1S4 5 7 5Z"/><path d="M5 10h6m-3-3v6m7-3h1m2 2h1"/></svg>"#,
);
const ICONS: [Icon; 6] = [
    Icon::Svg(&VIDEO),
    Icon::Svg(&appearance::APPS),
    Icon::Ellipsis,
    Icon::FileText,
    Icon::Image,
    Icon::Svg(&GAME),
];

pub(super) fn wide() -> bool {
    gui::environment::window_size().is_some_and(|(w, _)| w >= 1040.0)
}
pub(super) fn surface(a: u32, b: u32) -> LinearGradient {
    LinearGradient::new(
        145.0,
        [
            Stop {
                at: Calc::fraction(0.0),
                color: StopColor::Color(hex(a)),
            },
            Stop {
                at: Calc::fraction(1.0),
                color: StopColor::Color(hex(b)),
            },
        ]
        .into(),
    )
}
fn leaf_icon() -> Element {
    let blade = gui::Path::builder()
        .move_to(4., 27.)
        .quad_to(2., 8., 31., 3.)
        .quad_to(29., 27., 10., 30.)
        .close()
        .build();
    gui::figures(vec![
        gui::Figure::new(blade, paint(0xbdf69a, 0x42a540, 34.)),
        gui::Path::builder()
            .move_to(5., 32.)
            .quad_to(13., 19., 25., 11.)
            .stroke(hex(0x35744c), 2.),
    ])
    .width(34.0)
    .height(34.0)
    .into_element()
}
fn paint(a: u32, b: u32, size: f32) -> gui::PathStyle {
    gui::PathStyle::fill(gui::scene::Gradient::Linear {
        start: (0.0, 0.0),
        end: (size, size),
        stops: [(0.0, hex(a)), (1.0, hex(b))].into(),
    })
}
pub(super) fn drive_icon(size: f32, brand: bool) -> Element {
    if brand {
        static LOGO: std::sync::OnceLock<gui::ImageSource> = std::sync::OnceLock::new();
        let source = LOGO.get_or_init(|| {
            gui::ImageSource::from_png(include_bytes!("../../assets/ui/disk-scout.png")).unwrap()
        });
        return gui::image(source.clone())
            .width(size)
            .height(size)
            .radius(7.)
            .into_element();
    }
    let s = size / 48.0;
    let p = |x: f32| x * s;
    let top = gui::Path::builder()
        .move_to(p(4.), p(30.))
        .line_to(p(11.), p(9.))
        .quad_to(p(12.), p(6.), p(15.), p(6.))
        .line_to(p(34.), p(6.))
        .quad_to(p(36.), p(6.), p(37.), p(9.))
        .line_to(p(45.), p(30.))
        .close()
        .build();
    let face = gui::Path::builder()
        .move_to(p(4.), p(29.))
        .line_to(p(45.), p(29.))
        .line_to(p(45.), p(37.))
        .quad_to(p(45.), p(41.), p(41.), p(41.))
        .line_to(p(8.), p(41.))
        .quad_to(p(4.), p(41.), p(4.), p(37.))
        .close()
        .build();
    let figures = vec![
        gui::Figure::new(top, paint(0xe1e5f4, 0x8996b1, size)),
        gui::Figure::new(face, paint(0x606d9e, 0x292f5e, size)),
        gui::Path::circle(p(37.), p(35.), p(2.)).fill(hex(0x98eb6c)),
    ];
    gui::figures(figures)
        .width(size)
        .height(size)
        .into_element()
}

fn panel() -> gui::Div {
    flex_column()
        .padding(14.0)
        .gap(8.0)
        .radius(14.0)
        .border(1.0)
        .border_color(hex(LINE))
        .background(hex(CARD))
        .background_image(appearance::panel())
}

fn capacity(state: State, wide: bool) -> Element {
    flex_row()
        .gap(14.0)
        .height(if wide { 90.0 } else { 56.0 })
        .flex_shrink(0.0)
        .child(drive_icon(if wide { 62.0 } else { 38.0 }, false))
        .child(
            rest()
                .child(label("Local Disk", if wide { 22.0 } else { 17.0 }).font_weight(650))
                .child(
                    live(
                        move || match state.disk.get().0 {
                            0 => "Measuring capacity…".into(),
                            n => format!("{} total", bytes(n)),
                        },
                        12.0,
                    )
                    .text_color(hex(MUTED)),
                ),
        )
        .child(
            rest()
                .flex_grow(2.0)
                .gap(6.0)
                .child(
                    flex_row()
                        .child(rest().child(live(
                            move || {
                                let (a, f) = state.disk.get();
                                format!("{} used", bytes(a.saturating_sub(f)))
                            },
                            13.0,
                        )))
                        .child(
                            live(
                                move || {
                                    let (a, f) = state.disk.get();
                                    format!(
                                        "{} free ({:.0}%)",
                                        bytes(f),
                                        100.0 * f as f64 / a.max(1) as f64
                                    )
                                },
                                13.0,
                            )
                            .text_color(hex(MUTED)),
                        ),
                )
                .child(
                    div()
                        .height(if wide { 18.0 } else { 10.0 })
                        .radius(9.0)
                        .overflow(Overflow::Hidden)
                        .background(hex(LINE))
                        .child(
                            div()
                                .height(if wide { 18.0 } else { 10.0 })
                                .background_image(appearance::gradient(
                                    94.,
                                    [(0., 0xbe8ffa), (0.55, 0x966ff3), (1., 0x797cf3)],
                                ))
                                .width(move || {
                                    let (a, f) = state.disk.get();
                                    Length::Fraction(a.saturating_sub(f) as f32 / a.max(1) as f32)
                                }),
                        ),
                ),
        )
        .into_element()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    index: usize,
    size: u64,
    parts: Vec<u64>,
    classified: bool,
}

fn groups(state: State) -> Vec<Group> {
    if let Some(index) = state.explorer.inventory.get() {
        return index
            .sizes
            .iter()
            .enumerate()
            .filter(|(_, v)| **v > 0)
            .map(|(k, v)| Group {
                index: k,
                size: *v,
                parts: index.parts[k].clone(),
                classified: true,
            })
            .collect();
    }
    state.items.with(|items| {
        GROUPS
            .iter()
            .enumerate()
            .filter_map(|(index, name)| {
                let mut sizes = items
                    .iter()
                    .filter(|i| i.group == *name && i.size > 0)
                    .map(|i| i.size);
                let mut parts: Vec<_> = sizes.by_ref().take(16).collect();
                let tail = sizes.fold(0u64, u64::saturating_add);
                if tail > 0 {
                    parts.push(tail);
                }
                let size = parts.iter().copied().fold(0u64, u64::saturating_add);
                (size > 0).then_some(Group {
                    index,
                    size,
                    parts,
                    classified: false,
                })
            })
            .collect()
    })
}

impl Group {
    fn label(&self) -> &'static str {
        if self.classified {
            NAMES[self.index]
        } else {
            look(GROUPS[self.index]).0
        }
    }
    fn glyph(&self) -> Icon {
        if self.classified {
            ICONS[self.index]
        } else {
            look(GROUPS[self.index]).1
        }
    }
    fn open(&self, state: State) {
        if self.classified {
            Page::Kind(self.index).open(state);
        } else {
            state.filter.set(None);
            state.group.set(Some(GROUPS[self.index]));
        }
    }
}
pub(super) fn wedge(
    c: f32,
    inner: f32,
    outer: f32,
    start: f32,
    end: f32,
    color: u32,
) -> gui::Figure {
    let steps = ((end - start) * outer / 3.0).ceil().max(1.0) as usize;
    let point = |r: f32, t: f32| (c + r * t.cos(), c + r * t.sin());
    let (x, y) = point(outer, start);
    let mut path = gui::Path::builder().move_to(x, y);
    for i in 1..=steps {
        let (x, y) = point(outer, start + (end - start) * i as f32 / steps as f32);
        path = path.line_to(x, y);
    }
    for i in (0..=steps).rev() {
        let (x, y) = point(inner, start + (end - start) * i as f32 / steps as f32);
        path = path.line_to(x, y);
    }
    let hue = hex(color);
    let axis = (start + end) * 0.5;
    gui::Figure::new(
        path.close().build(),
        gui::PathStyle::fill(gui::scene::Gradient::Linear {
            start: point(inner, axis),
            end: point(outer, axis),
            stops: [
                (0., hue.mix_oklab(hex(0x25203f), 0.24)),
                (0.55, hue),
                (1., hue.mix_oklab(hex(0xf6edff), 0.18)),
            ]
            .into(),
        }),
    )
}

fn ring(data: &[Group], diameter: f32, state: State) -> Element {
    let total = data.iter().map(|g| g.size).fold(0u64, u64::saturating_add);
    let c = diameter / 2.0;
    let mut shapes = vec![wedge(c, c * 0.33, c - 1.0, 0.0, TAU, LINE)];
    let mut hit_zones = Vec::new();
    let mut labels = Vec::new();
    let mut start = -FRAC_PI_2;
    for g in data {
        let span = TAU * (g.size as f64 / total as f64) as f32;
        let end = start + span;
        let gap = 0.005_f32.min(span / 5.0);
        let color = COLORS[g.index];
        shapes.push(wedge(c, c * 0.33, c * 0.84, start + gap, end - gap, color));
        let mut pos = start;
        for size in &g.parts {
            let next = pos + span * (*size as f64 / g.size as f64) as f32;
            let gap = 0.004_f32.min((next - pos) / 5.0);
            shapes.push(wedge(c, c * 0.85, c - 1.0, pos + gap, next - gap, color));
            pos = next;
        }
        if span > (if diameter > 360.0 { 0.37 } else { 0.86 }) {
            let angle = start + span / 2.0;
            let group = g.clone();
            let width = (diameter * 0.23).min(115.0);
            labels.push(
                flex_column()
                    .position(Position::Absolute)
                    .left(c + c * 0.65 * angle.cos() - width / 2.0)
                    .top(c + c * 0.65 * angle.sin() - if diameter > 360.0 { 30.0 } else { 17.0 })
                    .width(width)
                    .align_items(Align::Center)
                    .focusable()
                    .role(gui::Role::Button)
                    .on_click(move |_| {
                        group.open(state);
                    })
                    .child(icon(g.glyph()).size(if diameter > 360.0 { 25.0 } else { 14.0 }))
                    .child(
                        label(g.label(), if diameter > 360.0 { 16.0 } else { 12.0 })
                            .font_weight(650)
                            .truncate(true),
                    )
                    .child(label(
                        bytes(g.size),
                        if diameter > 360.0 { 14.0 } else { 11.0 },
                    )),
            );
        }
        hit_zones.push((end + FRAC_PI_2, g.clone()));
        start = end;
    }
    div()
        .width(diameter)
        .height(diameter)
        .flex_shrink(0.0)
        .child(gui::figures(shapes).width(diameter).height(diameter))
        .child(
            flex_column()
                .position(Position::Absolute)
                .inset(0.0)
                .align_items(Align::Center)
                .justify_content(Justify::Center)
                .child(
                    label(bytes(total), if diameter >= 300.0 { 29.0 } else { 18.0 })
                        .font_weight(700),
                )
                .child(label("Scanned space", 12.0).text_color(hex(MUTED))),
        )
        .children(labels)
        .on_click(move |e| {
            let x = e.x - e.bounds.x - c;
            let y = e.y - e.bounds.y - c;
            if !(c * 0.33..=c).contains(&x.hypot(y)) {
                return;
            }
            let at = (y.atan2(x) + FRAC_PI_2).rem_euclid(TAU);
            if let Some((_, g)) = hit_zones.iter().find(|(end, _)| at < *end) {
                g.open(state);
            }
        })
        .into_element()
}

pub(super) fn footer(state: State, inspected: Option<Signal<Option<PathBuf>>>) -> Element {
    let review = alert_dialog("Review selection", move |p| {
        let limit = Signal::new(50usize);
        p.child(scroll_area().height(250.0).child(dynamic_view(
            move || {
                state.items.with(|items| {
                    state.selected.with(|ids| {
                        (
                            ids.len(),
                            items
                                .iter()
                                .filter(|i| ids.contains(&i.id))
                                .take(limit.get())
                                .cloned()
                                .collect::<Vec<_>>(),
                        )
                    })
                })
            },
            move |(count, items)| {
                let mut rows = flex_column().gap(8.0);
                for i in items {
                    let id = i.id.clone();
                    rows = rows.child(
                        flex_row()
                            .gap(8.0)
                            .child(appearance::check(|| CheckedState::Checked).on_change(
                                move |on: bool| {
                                    if !on {
                                        state.selected.update(|s| {
                                            s.remove(&id);
                                        });
                                    }
                                },
                            ))
                            .child(
                                rest()
                                    .child(label(i.name.clone(), 14.0).truncate(true))
                                    .child(
                                        label(i.path.display().to_string(), 11.0)
                                            .truncate(true)
                                            .text_color(hex(MUTED)),
                                    ),
                            )
                            .child(label(bytes(i.size), 13.0)),
                    );
                }
                if *count > items.len() {
                    rows = rows.child(
                        button(ButtonVariant::Outline, ButtonSize::Sm)
                            .child("Show more")
                            .on_click(move |_| limit.update(|v| *v += 50)),
                    );
                }
                rows
            },
        )))
        .footer(|f| f.cancel("Done"))
    })
    .trigger(
        button(ButtonVariant::Outline, ButtonSize::Sm)
            .height(move || if wide() { 47. } else { 32. })
            .width(move || if wide() { 177. } else { 112. })
            .padding_left(20.)
            .padding_right(20.)
            .disabled(move || state.selected.with(BTreeSet::is_empty))
            .child(label("Review selection", 15.)),
    );
    flex_row()
        .min_height(move || {
            if !wide() {
                return 52.;
            }
            match state.browse.get() {
                Some(Page::Large) => 82.,
                Some(Page::Media) => 94.,
                Some(Page::Apps) => 87.,
                Some(Page::Downloads) => 89.,
                Some(Page::Duplicates | Page::Old) => 93.,
                _ => 86.,
            }
        })
        .background_image(surface(0x252a41, 0x171e32))
        .padding(move || if wide() { 16.0 } else { 9.0 })
        .gap(12.0)
        .radius(12.0)
        .border(1.0)
        .border_color(hex(LINE))
        .background(hex(CARD))
        .child(leaf_icon())
        .child(
            rest()
                .child(
                    live(
                        move || format!("Selected to clean: {}", bytes(state.selected_total())),
                        15.0,
                    )
                    .text_size(move || if wide() { 19.0 } else { 13.0 })
                    .truncate(true)
                    .font_weight(650),
                )
                .child(
                    live(
                        move || {
                            let count = state.selected.with(BTreeSet::len);
                            format!("{count} {}", if count == 1 { "item" } else { "items" })
                        },
                        13.0,
                    )
                    .text_color(hex(MUTED)),
                ),
        )
        .child(show(
            move || wide() && state.browse.get() == Some(Page::Duplicates),
            move || {
                button(ButtonVariant::Outline, ButtonSize::Sm)
                    .height(45.)
                    .child("Deselect all")
                    .disabled(move || state.selected.with(BTreeSet::is_empty))
                    .on_click(move |_| state.selected.set(BTreeSet::new()))
            },
        ))
        .child(review)
        .child(show(
            move || wide() && inspected.is_some() && state.browse.get() == Some(Page::Large),
            move || {
                button(ButtonVariant::Outline, ButtonSize::Sm)
                    .height(45.)
                    .icon_start(icon(Icon::FolderSearch).size(16.))
                    .child(access::REVEAL_LABEL)
                    .disabled(move || inspected.is_none_or(|p| p.with(Option::is_none)))
                    .on_click(move |_| {
                        if let Some(path) = inspected.and_then(|p| p.get_untracked()) {
                            access::reveal(&path)
                        }
                    })
            },
        ))
        .child(confirm_clean(state))
        .into_element()
}

pub(super) fn overview(state: State) -> Element {
    let tab = Signal::new(0usize);
    let body = dynamic_view(
        move || gui::environment::window_size().map_or((800, 600), |(w, h)| (w as u32, h as u32)),
        move |(w, h)| {
            let wide = *w >= 1040;
            let sidebar = if wide { 229.0 } else { 180.0 };
            let content_padding = if wide { 24.0 } else { 20.0 };
            let content_width = *w as f32 - sidebar - 2.0 * content_padding;
            let chart_width = if *w < 760 {
                content_width
            } else {
                (content_width - 12.0) * 0.475
            };
            let map_width = chart_width - 30.0;
            let diameter = map_width
                .min(*h as f32 - if wide { 345.0 } else { 235.0 })
                .clamp(170.0, 660.0);
            let chart = panel()
                .flex_grow(0.95)
                .flex_basis(0.0)
                .min_width(0.0)
                .child(
                    flex_row()
                        .height(if wide { 40.0 } else { 30.0 })
                        .padding(3.0)
                        .radius(20.0)
                        .border(1.0)
                        .border_color(hex(LINE))
                        .background(hex(0x282c43))
                        .child(
                            div()
                                .position(Position::Absolute)
                                .left(3.)
                                .right(3.)
                                .top(3.)
                                .bottom(3.)
                                .pass_through()
                                .child(
                                    div()
                                        .height(pct(100.))
                                        .width(pct(100. / 3.))
                                        .radius(18.)
                                        .background(hex(0x5c4dab))
                                        .pass_through()
                                        .transition(gui::motion::Properties::TRANSFORM)
                                        .duration_ms(230.)
                                        .ease(gui::motion::Easing::STANDARD)
                                        .translate_x(move || {
                                            gui::style::Calc::fraction(tab.get() as f32)
                                        }),
                                ),
                        )
                        .children(
                            ["Space Map", "Top Folders", "File Types"]
                                .into_iter()
                                .enumerate()
                                .map(|(i, name)| {
                                    flex_row()
                                        .height(pct(100.))
                                        .flex_grow(1.0)
                                        .flex_basis(0.0)
                                        .radius(18.0)
                                        .justify_content(Justify::Center)
                                        .with_interaction(move |node, input| {
                                            node.transition(gui::motion::Properties::DEFAULT)
                                                .duration_ms(130.)
                                                .scale(
                                                    move || if input.pressed() { 0.96 } else { 1. },
                                                )
                                                .background(move || {
                                                    if input.hovered() && tab.get() != i {
                                                        hex(0x393952)
                                                    } else {
                                                        Color::TRANSPARENT
                                                    }
                                                })
                                        })
                                        .focusable()
                                        .role(gui::Role::Button)
                                        .on_click(move |_| {
                                            tab.set(i);
                                            if i > 0
                                                && state
                                                    .explorer
                                                    .root
                                                    .get_untracked()
                                                    .as_os_str()
                                                    .is_empty()
                                            {
                                                state.explorer.load(state.dirs.get_untracked().1);
                                            }
                                        })
                                        .child(
                                            label(name, if wide { 16.0 } else { 11.0 })
                                                .truncate(true),
                                        )
                                }),
                        ),
                )
                .child(dynamic_view(
                    move || tab.get(),
                    move |mode| {
                        if *mode == 0 {
                            flex_column()
                                .align_items(Align::Center)
                                .justify_content(Justify::Center)
                                .flex_grow(1.0)
                                .child(dynamic_view(
                                    move || groups(state),
                                    move |v| ring(v, diameter, state),
                                ))
                                .into_element()
                        } else {
                            let folders = *mode == 1;
                            dynamic_view(
                                move || {
                                    state
                                        .explorer
                                        .inventory
                                        .with(|v| v.as_ref().map(std::sync::Arc::as_ptr))
                                },
                                move |_| {
                                    let Some(index) = state.explorer.inventory.get_untracked()
                                    else {
                                        return div()
                                            .height(diameter)
                                            .child(state.explorer.live_breakdown(folders))
                                            .into_element();
                                    };
                                    let mut list = flex_column().gap(4.0);
                                    if folders {
                                        for (p, size) in index.folders.iter().take(50) {
                                            let path = p.clone();
                                            list = list.child(
                                                flex_row()
                                                    .height(30.0)
                                                    .gap(6.0)
                                                    .focusable()
                                                    .role(gui::Role::Button)
                                                    .on_click(move |_| {
                                                        state.explorer.active.set(true);
                                                        state.explorer.load(path.clone());
                                                    })
                                                    .child(icon(Icon::Folder).size(14.0))
                                                    .child(
                                                        rest().child(
                                                            label(
                                                                p.file_name()
                                                                    .unwrap_or_default()
                                                                    .to_string_lossy(),
                                                                13.0,
                                                            )
                                                            .truncate(true),
                                                        ),
                                                    )
                                                    .child(label(bytes(*size), 13.0)),
                                            );
                                        }
                                    } else {
                                        for (ext, size) in index.types.iter().take(50) {
                                            list = list.child(
                                                flex_row()
                                                    .height(28.0)
                                                    .child(rest().child(label(
                                                        if ext.is_empty() {
                                                            "No extension"
                                                        } else {
                                                            ext
                                                        },
                                                        13.0,
                                                    )))
                                                    .child(label(bytes(*size), 13.0)),
                                            );
                                        }
                                    }
                                    scroll_area().height(diameter).child(list).into_element()
                                },
                            )
                            .into_element()
                        }
                    },
                ));
            let usage = panel()
                .child(
                    label("What’s using your space?", if wide { 21.0 } else { 15.0 })
                        .font_weight(650),
                )
                .child(dynamic_view(
                    move || groups(state),
                    move |data| {
                        let mut ordered = data.clone();
                        ordered.sort_by_key(|g| std::cmp::Reverse(g.size));
                        let mut rows = flex_column().gap(2.0);
                        let sum = data.iter().map(|g| g.size).fold(0u64, u64::saturating_add);
                        for g in ordered {
                            let group = g.clone();
                            rows = rows.child(
                                flex_row()
                                    .height(if wide { 36.0 } else { 27.0 })
                                    .gap(8.0)
                                    .border_bottom(1.0)
                                    .border_color(hex(LINE))
                                    .focusable()
                                    .role(gui::Role::Button)
                                    .on_click(move |_| group.open(state))
                                    .child(
                                        icon(g.glyph())
                                            .size(if wide { 20.0 } else { 14.0 })
                                            .text_color(hex(COLORS[g.index])),
                                    )
                                    .child(
                                        rest().child(
                                            label(g.label(), if wide { 16.0 } else { 13.0 })
                                                .truncate(true),
                                        ),
                                    )
                                    .child(label(bytes(g.size), if wide { 15.0 } else { 12.0 }))
                                    .child(div().width(if wide { 65.0 } else { 38.0 }).child(
                                        label(
                                            format!(
                                                "{:.1}%",
                                                100.0 * g.size as f64 / sum.max(1) as f64
                                            ),
                                            if wide { 14.0 } else { 11.0 },
                                        ),
                                    ))
                                    .child(icon(Icon::ChevronRight).size(12.0)),
                            );
                        }
                        rows
                    },
                ))
                .child(show(
                    move || state.explorer.inventory.with(Option::is_none),
                    move || everything_else(state),
                ));
            let opportunities = panel()
                .child(
                    flex_row()
                        .gap(8.0)
                        .child(icon(Icon::Sparkles).size(20.0).text_color(hex(0xf2c86c)))
                        .child(
                            rest().child(
                                flex_row()
                                    .gap(6.)
                                    .role(gui::Role::Button)
                                    .focusable()
                                    .on_click(move |_| {
                                        state.filter.set(None);
                                        state.group.set(Some(catalog::SYSTEM));
                                    })
                                    .child(
                                        label(
                                            "Cleanup Opportunities",
                                            if wide { 20.0 } else { 14.0 },
                                        )
                                        .font_weight(650)
                                        .truncate(true),
                                    )
                                    .child(icon(Icon::ChevronRight).size(14.)),
                            ),
                        )
                        .child(show(
                            move || wide,
                            move || {
                                div()
                                    .radius(16.0)
                                    .padding(5.0)
                                    .background(hex(0x254a39))
                                    .child(dynamic_view(
                                        move || {
                                            (
                                                state.explorer.inventory.with(|v| {
                                                    v.as_ref().map(std::sync::Arc::as_ptr)
                                                }),
                                                state.explorer.copies.with(|v| {
                                                    v.as_ref().map(std::sync::Arc::as_ptr)
                                                }),
                                                state.items.with(|v| {
                                                    v.iter()
                                                        .filter(|i| i.risk == Risk::Safe)
                                                        .map(|i| (i.path.clone(), i.size))
                                                        .collect::<Vec<_>>()
                                                }),
                                            )
                                        },
                                        move |(_, _, safe)| {
                                            let safe_paths: BTreeSet<_> =
                                                safe.iter().map(|(p, _)| p.as_path()).collect();
                                            let mut size = safe
                                                .iter()
                                                .fold(0u64, |s, (_, b)| s.saturating_add(*b));
                                            if let Some(index) =
                                                state.explorer.inventory.get_untracked()
                                            {
                                                let home = state.dirs.get_untracked().0;
                                                let copies = state.explorer.copies.get_untracked();
                                                for f in &index.files {
                                                    if (f.len > 1_000_000_000
                                                        || inventory::old(f)
                                                        || copies.as_ref().is_some_and(|c| {
                                                            c.contains_key(&f.path)
                                                        }))
                                                        && f.path.starts_with(&home)
                                                        && !f
                                                            .path
                                                            .ancestors()
                                                            .any(|p| safe_paths.contains(p))
                                                    {
                                                        size = size.saturating_add(f.bytes);
                                                    }
                                                }
                                            }
                                            label(
                                                format!("Potential to free ~{}", bytes(size)),
                                                12.0,
                                            )
                                            .text_color(hex(0xb7edc8))
                                        },
                                    ))
                            },
                        )),
                )
                .child(
                    show(
                        move || state.explorer.inventory.with(Option::is_some),
                        move || {
                            flex_column()
                                .children(
                                    [Page::Large, Page::Duplicates, Page::Old]
                                        .map(|p| opportunity(state, p, wide)),
                                )
                                .child(cache_row(state, wide))
                        },
                    )
                    .or_else(move || {
                        flex_column().children(GROUPS.map(|g| {
                            show(
                                move || state.group_total(Some(g)) > 0,
                                move || overview_line(state, g),
                            )
                        }))
                    }),
                );
            let columns = if *w < 760 {
                flex_column()
            } else {
                flex_row().align_items(Align::Stretch)
            };
            columns.gap(12.0).child(chart).child(
                rest()
                    .flex_grow(1.05)
                    .gap(if wide { 16.0 } else { 8.0 })
                    .child(usage)
                    .child(opportunities),
            )
        },
    );
    flex_column()
        .height(pct(100.0))
        .gap(10.0)
        .child(dynamic_view(wide, move |w| capacity(state, *w)))
        .child(
            div()
                .flex_grow(1.0)
                .min_height(0.0)
                .child(scroll_area().height(pct(100.0)).child(
                    flex_column().gap(10.0).child(body).child(show(
                        move || !state.summary.with(String::is_empty),
                        move || claude_summary(state),
                    )),
                )),
        )
        .child(footer(state, None))
        .into_element()
}

fn opportunity(state: State, page: Page, wide: bool) -> Element {
    dynamic_view(
        move || {
            (
                state
                    .explorer
                    .inventory
                    .with(|v| v.as_ref().map(std::sync::Arc::as_ptr)),
                state
                    .explorer
                    .copies
                    .with(|v| v.as_ref().map(std::sync::Arc::as_ptr)),
            )
        },
        move |_| {
            let Some(index) = state.explorer.inventory.get_untracked() else {
                return div().into_element();
            };
            let copies = state.explorer.copies.get_untracked();
            let verify = page == Page::Duplicates && copies.is_none();
            let records: std::sync::Arc<Vec<usize>> = std::sync::Arc::new(
                index
                    .files
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| match page {
                        Page::Large => r.len > 1_000_000_000,
                        Page::Old => inventory::old(r),
                        Page::Duplicates => {
                            copies.as_ref().is_some_and(|c| c.contains_key(&r.path))
                        }
                        _ => false,
                    })
                    .map(|(i, _)| i)
                    .collect(),
            );
            let sum = records
                .iter()
                .fold(0u64, |n, i| n.saturating_add(index.files[*i].bytes));
            let count = records.len();
            let checked = records.clone();
            let cindex = index.clone();
            let title = match page {
                Page::Large => "Large files",
                Page::Old => "Old files",
                _ => "Duplicates",
            };
            let desc = match page {
                Page::Large => "Files over 1 GB",
                Page::Old => "Unmodified for 1+ year",
                _ => "Identical file contents",
            };
            flex_row()
                .height(if wide { 58.0 } else { 40.0 })
                .gap(8.0)
                .border_top(1.0)
                .border_color(hex(LINE))
                .child(
                    appearance::check(move || {
                        state.selected.with(|s| {
                            appearance::selection(checked.iter().map(|i| {
                                s.contains(cindex.files[*i].path.to_string_lossy().as_ref())
                            }))
                        })
                    })
                    .disabled(move || state.phase.get() != Phase::Idle || (count == 0 && !verify))
                    .on_change(move |on| {
                        if verify {
                            page.open(state);
                            return;
                        }
                        files::batch(state, &index, &records, copies.as_deref(), on);
                    }),
                )
                .child(
                    icon(page.glyph())
                        .size(if wide { 22. } else { 16. })
                        .stroke_width(1.8)
                        .text_color(hex(0xdad9ed)),
                )
                .child(
                    rest()
                        .focusable()
                        .role(gui::Role::Button)
                        .on_click(move |_| page.open(state))
                        .child(label(title, if wide { 17.0 } else { 13.0 }).font_weight(650))
                        .child(
                            label(
                                if verify {
                                    "Compare files to find copies".into()
                                } else {
                                    format!("{desc} · {count} items")
                                },
                                if wide { 13.0 } else { 11.0 },
                            )
                            .truncate(true)
                            .text_color(hex(MUTED)),
                        ),
                )
                .child(label(
                    if verify { "Scan".into() } else { bytes(sum) },
                    if wide { 17.0 } else { 12.0 },
                ))
                .into_element()
        },
    )
    .into_element()
}

fn cache_row(state: State, wide: bool) -> Element {
    flex_row()
        .height(if wide { 58.0 } else { 40.0 })
        .gap(8.0)
        .border_top(1.0)
        .border_color(hex(LINE))
        .child(
            appearance::check(move || state.safe_selection())
                .disabled(move || state.phase.get() != Phase::Idle)
                .on_change(move |on| state.tick_safe(on)),
        )
        .child(
            icon(Icon::Archive)
                .size(if wide { 22. } else { 16. })
                .stroke_width(1.8)
                .text_color(hex(0xdad9ed)),
        )
        .child(
            rest()
                .child(
                    label(
                        "App caches & temporary files",
                        if wide { 16.0 } else { 13.0 },
                    )
                    .truncate(true)
                    .font_weight(650),
                )
                .child(
                    label(
                        "Rebuildable items from the cleanup scan",
                        if wide { 13.0 } else { 11.0 },
                    )
                    .truncate(true)
                    .text_color(hex(MUTED)),
                ),
        )
        .child(live(
            move || {
                bytes(
                    state
                        .items
                        .with(|items| total(items.iter().filter(|i| i.risk == Risk::Safe))),
                )
            },
            if wide { 16.0 } else { 12.0 },
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn filename_index(p: &std::path::Path) -> usize {
        p.to_string_lossy().bytes().map(usize::from).sum()
    }
    fn sample_path(root: &std::path::Path, k: usize, i: usize) -> std::path::PathBuf {
        let apps = [
            "Final Cut Pro",
            "Photoshop",
            "Xcode",
            "Visual Studio Code",
            "Slack",
            "Spotify",
            "Figma",
        ];
        if k == 1 {
            return root
                .join("Applications")
                .join(format!("{}.app", apps[i % apps.len()]))
                .join("Contents/Resources")
                .join(format!("MediaKit-{i}.bundle"));
        }
        if (i % 7 == 1 && k == 2) || (k == 5 && i % 4 == 1) {
            let installers = [
                "Xcode.dmg",
                "Photoshop.dmg",
                "Windows-11.iso",
                "Figma-Desktop.dmg",
            ];
            let archives = [
                "Project_Assets.zip",
                "Media_Library.rar",
                "Textures.7z",
                "Conference_Materials.zip",
            ];
            let names = if k == 2 { installers } else { archives };
            return root.join("Downloads").join(if i < 28 {
                names[(i / 4) % 4].into()
            } else {
                format!("Build-{i}-{}", names[(i / 4) % 4])
            });
        }
        let (folder, names) = match k {
            0 => (
                "Movies",
                [
                    "Iceland Trip 4K.mp4",
                    "Project_Titan_Final.mov",
                    "Lake Hike.mov",
                    "City Timelapse 4K.mp4",
                    "Coastline Aerial.mp4",
                ],
            ),
            3 => (
                "Documents",
                [
                    "Product Roadmap.pdf",
                    "Meeting Notes.docx",
                    "Website Mockup.pdf",
                    "Thesis Draft.docx",
                    "Budget Review.xlsx",
                ],
            ),
            4 => (
                "Pictures",
                [
                    "Lake Mountain Wallpaper.jpg",
                    "Lavender Field.dng",
                    "Family Reunion.jpg",
                    "Sunrise Mountains.heic",
                    "Buddy Portrait.jpg",
                ],
            ),
            5 => (
                "Games",
                [
                    "Landscape Collection.pak",
                    "Flight Simulator.pak",
                    "Vehicle Pack.pak",
                    "Terrain Assets.pak",
                    "Snow Valley.pak",
                ],
            ),
            _ => (
                "Documents/Archives",
                [
                    "Data Backup.zip",
                    "Project Assets.zip",
                    "Studio Samples.tar",
                    "Campaign Files.rar",
                    "Archive 2023.7z",
                ],
            ),
        };
        let name = if i < names.len() {
            names[i].into()
        } else {
            format!("{:03}-{}", i, names[i % names.len()])
        };
        root.join(if i % 9 == 3 { "Downloads" } else { folder })
            .join(name)
    }
    #[test]
    fn reference_layout_and_navigation() {
        use std::sync::Arc;
        let mut scene = gui::Scenario::measuring(
            || {
                shadcn::install(
                    shadcn::theme::ThemeSpec::default()
                        .theme()
                        .scheme(shadcn::Scheme::Dark),
                    shadcn::VEGA,
                );
                gui::component::on_mounted(|| gui::environment::set_window_size((1536., 1024.)));
                let state = State::new();
                state.disk.set((1024 << 30, 283 << 30));
                let mut index = inventory::Inventory::default();
                index.root = "/Users/sample".into();
                for (k, amount) in [220, 142, 56, 49, 87, 187].iter().enumerate() {
                    let unit = 1u64 << 30;
                    index.sizes[k] = amount * unit;
                    let mut remaining = amount * unit;
                    let mut i = 0;
                    while remaining > 0 {
                        let size = remaining.min(if i < 5 {
                            unit * [20, 15, 10, 7, 4][i] / if k == 0 { 1 } else { 2 }
                        } else {
                            unit / 2
                        });
                        let old = (i + k) % 4 == 1;
                        let modified = std::time::SystemTime::now()
                            - std::time::Duration::from_secs(if old {
                                (500 + (i as u64 * 131) % 3900) * 86400
                            } else {
                                i as u64 * 86400 / 3
                            });
                        let path = sample_path(&index.root, k, i);
                        index.files.push(Arc::new(inventory::Record {
                            path,
                            bytes: size,
                            len: size,
                            kind: k,
                            modified: Some(modified),
                        }));
                        remaining -= size;
                        i += 1;
                    }
                    for n in 0..11 {
                        index.parts[k].push(if n == 10 {
                            index.sizes[k] - index.parts[k].iter().sum::<u64>()
                        } else {
                            index.sizes[k] * (n + 2) / 90
                        });
                    }
                }
                index.folders = vec![(index.root.join("Movies"), 220 << 30)];
                index.types = vec![("mp4".into(), 220 << 30)];
                let mut duplicates = std::collections::BTreeMap::new();
                for (n, kind) in [4, 0, 3, 2, 3, 4, 0, 2].into_iter().enumerate() {
                    let original = index
                        .files
                        .iter()
                        .filter(|r| r.kind == kind && r.len < 1_000_000_000)
                        .nth(n)
                        .unwrap()
                        .clone();
                    for folder in ["Backup", "Shared"] {
                        let mut copy = (*original).clone();
                        copy.path = index
                            .root
                            .join(folder)
                            .join(original.path.file_name().unwrap());
                        duplicates.insert(copy.path.clone(), original.path.clone());
                        index.files.push(Arc::new(copy));
                    }
                }
                index.files.sort_by_key(|r| std::cmp::Reverse(r.bytes));
                state.explorer.copies.set(Some(Arc::new(duplicates)));
                let selected: Vec<_> = index
                    .files
                    .iter()
                    .filter(|r| {
                        (r.len > 1_000_000_000 && filename_index(&r.path) % 3 == 0)
                            || (inventory::old(r) && filename_index(&r.path) % 9 == 0)
                            || state
                                .explorer
                                .copies
                                .with_untracked(|c| c.as_ref().unwrap().contains_key(&r.path))
                    })
                    .map(|r| Item {
                        id: r.path.display().to_string(),
                        path: r.path.clone(),
                        name: r.path.file_name().unwrap().to_string_lossy().into_owned(),
                        group: "Reviewed files",
                        size: r.bytes,
                        risk: Risk::Review,
                        removal: crate::Removal::ReviewedFile {
                            len: r.len,
                            modified: r.modified.unwrap(),
                            keep: None,
                        },
                    })
                    .collect();
                state
                    .selected
                    .set(selected.iter().map(|i| i.id.clone()).collect());
                state.items.set(selected);
                state.dirs.set((index.root.clone(), index.root.clone()));
                state.explorer.root.set(index.root.clone());
                state
                    .explorer
                    .inventory
                    .update(|v| *v = Some(Arc::new(index)));
                state.items.update(|v| {
                    v.push(Item {
                        id: "sample-cache".into(),
                        path: "/Users/sample/Library/Caches".into(),
                        name: "App caches".into(),
                        group: catalog::SYSTEM,
                        size: 9 << 30,
                        risk: Risk::Safe,
                        removal: crate::Removal::Contents,
                    })
                });
                app(state)
            },
            1536,
            1024,
            1.0,
        )
        .unwrap();
        scene.settle().unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shots");
        std::fs::create_dir_all(&dir).unwrap();
        let window = scene.shot(false).unwrap();
        // The sidebar paint should extend to the left-hand corners of the native content area.
        for y in [0, 1023] {
            let corner = window.straight(0, y).unwrap();
            let sidebar = window.straight(100, y).unwrap();
            assert!(corner.iter().zip(sidebar).all(|(a, b)| a.abs_diff(b) <= 4));
            assert_eq!(corner[3], 255);
        }
        window.save_png(dir.join("disk-scout.png")).unwrap();
        scene.click_text("File Types").unwrap();
        scene.settle().unwrap();
        scene.locate("mp4").unwrap();
        scene.click_text("Top Folders").unwrap();
        scene.settle().unwrap();
        scene.locate("Movies").unwrap();
        for (title, file) in [
            ("Large Files", "large-files"),
            ("Photos & Videos", "media"),
            ("Apps", "apps"),
            ("Downloads", "downloads"),
            ("Duplicates", "duplicates"),
            ("Old Files", "old-files"),
            ("Settings", "settings"),
        ] {
            scene.click_text(title).unwrap();
            scene.settle().unwrap();
            scene
                .locate(if title == "Settings" {
                    "Scan Target"
                } else {
                    "Review selection"
                })
                .unwrap();
            scene
                .shot(false)
                .unwrap()
                .save_png(dir.join(format!("disk-scout-{file}.png")))
                .unwrap();
            match file {
                "large-files" => {
                    scene.click_text("Size (largest first)").unwrap();
                    scene.settle().unwrap();
                    scene.click_text("Name (A–Z)").unwrap();
                    scene.settle().unwrap();
                    scene.locate("Name (A–Z)").unwrap();
                }
                "media" => {
                    scene.click_text("Large videos (≥ 4 GB)").unwrap();
                    scene.settle().unwrap();
                    assert!(scene.locate("Lavender Field.dng").is_err());
                }
                "apps" => {
                    scene.resize(1200, 700).unwrap();
                    scene.settle().unwrap();
                    scene
                        .shot(false)
                        .unwrap()
                        .save_png(dir.join("disk-scout-apps-short.png"))
                        .unwrap();
                    scene.click_text("Show summary").unwrap();
                    scene.settle().unwrap();
                    scene.locate("App Storage").unwrap();
                    scene.click_text("Hide summary").unwrap();
                    scene.settle().unwrap();
                    assert!(scene.locate("App Storage").is_err());
                    scene.resize(1536, 1024).unwrap();
                    scene.settle().unwrap();
                    scene.click_text("Modified").unwrap();
                    scene.settle().unwrap();
                    scene.locate("Final Cut Pro.app").unwrap();
                }
                "downloads" => {
                    scene.click_text("Review archives").unwrap();
                    scene.settle().unwrap();
                    assert!(scene.locate("Xcode.dmg").is_err());
                }
                "old-files" => {
                    scene.click_text("By Location").unwrap();
                    scene.settle().unwrap();
                    scene.click_text("Files").unwrap();
                    scene.settle().unwrap();
                }
                _ => {}
            }
        }
        scene.click_text("Overview").unwrap();
        scene.settle().unwrap();
        scene.click_text("Cleanup Opportunities").unwrap();
        scene.settle().unwrap();
        scene.click_text("Categories").unwrap();
        scene.settle().unwrap();
        scene.click_text("App Data").unwrap();
        scene.settle().unwrap();
        scene.locate("Select All Safe").unwrap();
        scene
            .shot(false)
            .unwrap()
            .save_png(dir.join("disk-scout-app-data.png"))
            .unwrap();
        scene.resize(880, 620).unwrap();
        scene.settle().unwrap();
        scene.click_text("Large Files").unwrap();
        scene.settle().unwrap();
        scene.locate("Review selection").unwrap();
        scene.locate("Iceland Trip 4K.mp4").unwrap();
    }
}
