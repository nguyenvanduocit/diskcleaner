use super::*;

pub(super) fn disk_chart(
    parts: &[(String, u64, u32)],
    diam: f32,
    caption: &str,
    subparts: &[Vec<u64>],
    symbol: impl Fn(usize, &str) -> Element,
) -> gui::Div {
    let total = parts.iter().map(|p| p.1).sum::<u64>();
    let ctr = diam / 2.;
    let mut figures = Vec::new();
    let mut labels = vec![];
    let mut start = -FRAC_PI_2;
    for (i, (name, val, color)) in parts.iter().enumerate().filter(|(_, x)| x.1 > 0) {
        let span = TAU * (*val as f64 / total.max(1) as f64) as f32;
        let end = start + span;
        let gap = 0.005f32.min(span / 3.);
        let rings = subparts.get(i).filter(|p| !p.is_empty());
        let outer = if rings.is_some() {
            ctr * 0.88
        } else {
            ctr - 1.
        };
        figures.push(dashboard::wedge(
            ctr,
            ctr * 0.39,
            outer,
            start + gap,
            end - gap,
            *color,
        ));
        if let Some(files) = rings {
            let mut at = start;
            for &size in files {
                let next = at + span * (size as f64 / *val as f64) as f32;
                let edge = gap.min((next - at) * 0.2);
                figures.push(dashboard::wedge(
                    ctr,
                    outer + 0.7,
                    ctr - 1.,
                    at + edge,
                    next - edge,
                    *color,
                ));
                at = next;
            }
        }
        if span > 0.5 && diam >= 210. {
            let a = start + span / 2.;
            let w = diam * 0.29;
            let with_icon = diam >= 300. && span * ctr * 0.69 > 76.;
            let mut caption = flex_column()
                .position(Position::Absolute)
                .left(ctr + ctr * 0.69 * a.cos() - w / 2.)
                .top(ctr + ctr * 0.69 * a.sin() - if with_icon { 33. } else { 19. })
                .width(w)
                .align_items(Align::Center);
            if with_icon {
                caption = caption.child(symbol(i, name));
            }
            labels.push(
                caption
                    .child(title(name, 13.))
                    .child(label(bytes(*val), 12.)),
            );
        }
        start = end;
    }
    div()
        .width(diam)
        .height(diam)
        .child(gui::figures(figures).width(diam).height(diam))
        .child(
            flex_column()
                .position(Position::Absolute)
                .inset(0.)
                .align_items(Align::Center)
                .justify_content(Justify::Center)
                .child(title(bytes(total), 20.))
                .child(hint(caption)),
        )
        .children(labels)
}
fn bins(m: &Model) -> [u64; 4] {
    let mut a = [0u64; 4];
    for &i in &m.ids {
        let r = &m.index.files[i];
        let k = match r.len {
            10_000_000_000.. => 0,
            5_000_000_000.. => 1,
            2_000_000_000.. => 2,
            _ => 3,
        };
        a[k] += r.bytes
    }
    a
}
const BINS: [u32; 4] = [0xd779e7, 0xa573ee, 0x7095fa, 0x4fc7ec];
fn distribution(m: &Model) -> gui::Div {
    let bins = bins(m);
    let colors: Vec<_> = bins.into_iter().zip(BINS).collect();
    card()
        .padding(14.)
        .gap(9.)
        .justify_content(Justify::Center)
        .child(title("Size Distribution", 18.))
        .child(bar(&colors, 17.))
        .child(
            flex_row().gap(6.).children(
                ["> 10 GB", "5–10 GB", "2–5 GB", "< 2 GB"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, s)| {
                        rest()
                            .child(label(s, 13.).text_color(hex(BINS[i])))
                            .child(hint(bytes(bins[i])))
                    }),
            ),
        )
}
pub(super) fn dl_parts(m: &Model) -> Vec<(String, u64, u32)> {
    let inst = m.cat("Installers").1;
    let arc = m.cat("Archives").1;
    vec![
        ("Installers".into(), inst, PURPLE),
        ("Archives".into(), arc, GOLD),
        ("Other".into(), m.total.saturating_sub(inst + arc), BLUE),
    ]
}
fn media_sizes(m: &Model) -> gui::Div {
    let mut values = [0u64; 4];
    for &i in &m.ids {
        let r = &m.index.files[i];
        values[match r.len {
            4_000_000_000.. => 0,
            1_000_000_000.. => 1,
            100_000_000.. => 2,
            _ => 3,
        }] += r.bytes;
    }
    let mut v = card()
        .padding(10.)
        .gap(2.)
        .child(title("Media by Size", 17.))
        .child(bar(&values.into_iter().zip(BINS).collect::<Vec<_>>(), 13.));
    for (i, s) in ["≥ 4 GB", "1–4 GB", "100 MB–1 GB", "< 100 MB"]
        .iter()
        .enumerate()
    {
        v = v.child(
            flex_row()
                .height(19.)
                .gap(5.)
                .child(ink(Icon::CircleDot, BINS[i], 11.))
                .child(rest().child(label(*s, 13.)))
                .child(label(bytes(values[i]), 13.)),
        )
    }
    v
}
fn quick_picks(m: &Model, c: Controls) -> gui::Div {
    let mut v = card().padding(11.).gap(4.).child(
        flex_row()
            .gap(7.)
            .child(ink(Icon::Sparkles, GOLD, 19.))
            .child(title("Quick Picks", 18.)),
    );
    for (kind, name) in [
        ("Videos", "Large videos (≥ 4 GB)"),
        ("Photos", "Large photos (≥ 4 GB)"),
        ("", "Screen recordings"),
    ] {
        let val = m
            .ids
            .iter()
            .map(|&i| &m.index.files[i])
            .filter(|r| {
                if kind.is_empty() {
                    r.path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains("screen recording")
                } else {
                    category(r) == kind && r.len >= 4_000_000_000
                }
            })
            .map(|r| r.bytes)
            .sum();
        v = v.child(clickable(
            flex_row()
                .height(25.)
                .gap(7.)
                .border_top(1.)
                .border_color(hex(LINE))
                .child(ink(
                    if kind == "Photos" {
                        Icon::Image
                    } else {
                        Icon::Svg(&appearance::MOVIE)
                    },
                    PURPLE,
                    17.,
                ))
                .child(rest().child(label(name, 14.).truncate(true)))
                .child(hint(bytes(val)))
                .child(ink(Icon::ChevronRight, MUTED, 13.)),
            move || {
                c.set_filter(kind.to_owned());
                c.big.set(!kind.is_empty());
                c.q.set(if kind.is_empty() {
                    "Screen recording".into()
                } else {
                    String::new()
                });
            },
        ));
    }
    v
}
pub(super) fn summary(p: Page, m: &Model, c: Controls, width: i32) -> gui::Div {
    let height: f32 = match p {
        Page::Duplicates => 70.,
        Page::Old => 81.,
        Page::Media => 144.,
        Page::Downloads => 68.,
        _ => 125.,
    };
    let mut row = hrow().height(if width < 1040 {
        height.min(85.)
    } else {
        height
    });
    let n = m.ids.len();
    match p {
        Page::Old => {
            let oldest = m
                .ids
                .iter()
                .map(|&i| age_days(&m.index.files[i]))
                .max()
                .unwrap_or(0);
            row = row
                .child(stat(
                    Icon::Folder,
                    PURPLE,
                    "Old files",
                    format!("{n} files"),
                    "Modified > 1 year ago",
                ))
                .child(stat(
                    Icon::Layers,
                    PURPLE,
                    "Total size",
                    bytes(m.total),
                    "In scanned folders",
                ))
                .child(stat(
                    Icon::Calendar,
                    BLUE,
                    "Oldest file",
                    format!("{:.1} years", oldest as f64 / 365.),
                    "Since modification",
                ))
                .child(stat(
                    Icon::Sparkles,
                    GREEN,
                    "Potential cleanup",
                    bytes(m.total),
                    "Before review",
                ));
        }
        Page::Duplicates => {
            let groups = m.groups.len();
            for (g, col, val, k) in [
                (Icon::Copy, PURPLE, format!("{n} copies"), "Duplicate files"),
                (Icon::Layers, PURPLE, bytes(m.total), "Reclaimable space"),
                (
                    Icon::BadgeCheck,
                    GREEN,
                    groups.to_string(),
                    "Protected originals",
                ),
                (Icon::File, BLUE, n.to_string(), "Selectable for removal"),
            ] {
                row = row.child(
                    weight(flex_row(), 1.)
                        .gap(12.)
                        .padding_left(13.)
                        .border_right(1.)
                        .border_color(hex(LINE))
                        .child(ink(g, col, 34.))
                        .child(rest().child(title(val, 21.)).child(hint(k))),
                )
            }
        }
        Page::Media => {
            row = row
                .child(weight(
                    card().padding(12.).justify_content(Justify::Center).child(
                        flex_row().children(["Photos", "Videos"].map(|s| {
                            let (n, v) = m.cat(s);
                            let (g, col) = pict(s);
                            rest()
                                .child(
                                    flex_row()
                                        .gap(7.)
                                        .child(ink(g, col, 22.))
                                        .child(title(s, 16.)),
                                )
                                .child(title(bytes(v), 24.))
                                .child(hint(format!("{n} items")))
                        })),
                    ),
                    1.,
                ))
                .child(weight(media_sizes(m), 1.))
                .child(weight(quick_picks(m, c), 1.12))
        }
        Page::Downloads => {
            for (name, val, col) in dl_parts(m) {
                let key = if name == "Other" {
                    "Other downloads".into()
                } else {
                    name.clone()
                };
                row = row.child(clickable(
                    stat(pict(&name).0, col, "Downloads", &name, bytes(val)),
                    move || c.set_filter(key.clone()),
                ))
            }
        }
        _ => {
            let first = m
                .ids
                .iter()
                .copied()
                .max_by_key(|&i| m.index.files[i].bytes);
            row = row
                .child(stat(
                    Icon::Copy,
                    PURPLE,
                    if p == Page::Large {
                        "Files over 1 GB"
                    } else {
                        "Scanned files"
                    },
                    bytes(m.total),
                    format!("{n} files"),
                ))
                .child(weight(distribution(m), 1.4))
                .child(stat(
                    Icon::File,
                    BLUE,
                    "Largest file",
                    first.map_or_else(|| "—".into(), |i| filename(&m.index.files[i].path)),
                    first.map_or_else(String::new, |i| bytes(m.index.files[i].bytes)),
                ))
        }
    }
    row
}

pub(super) fn chart_tabs(options: &'static [&'static str], mode: Signal<usize>) -> Element {
    dynamic_view(
        move || mode.get(),
        move |active| {
            flex_row()
                .gap(2.)
                .padding(3.)
                .radius(16.)
                .background(hex(0x262d42))
                .children(
                    options
                        .iter()
                        .enumerate()
                        .map(|(i, &s)| chip(s, i == *active, move || mode.set(i))),
                )
        },
    )
    .into_element()
}
pub(super) fn ranking(rows: impl IntoIterator<Item = (String, String)>) -> Element {
    scroll_area()
        .height(pct(100.))
        .child(flex_column().children(rows.into_iter().map(|(k, v)| meta(k, v))))
        .into_element()
}
