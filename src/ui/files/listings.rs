mod apps;
mod charts;
mod table;
use super::workspace::{card, chip};
use super::{workspace::*, *};
use apps::apps;
use charts::{chart_tabs, disk_chart, dl_parts, ranking, summary};
use std::{
    f32::consts::{FRAC_PI_2, TAU},
    sync::Arc,
};
use table::{duplicate_table, file_table, inspector};

fn tabs(c: Controls, labels: Vec<(String, String)>) -> gui::Div {
    let labels = Arc::new(labels);
    flex_row().flex_wrap(true).gap(3.).child(dynamic_view(
        move || c.filter.get(),
        move |active| {
            flex_row()
                .flex_wrap(true)
                .gap(3.)
                .children(labels.iter().map(|(key, text)| {
                    let value = key.clone();
                    chip(text, key == active, move || c.set_filter(value.clone()))
                }))
        },
    ))
}
fn sort(c: Controls) -> Element {
    const MODES: [&str; 3] = ["Size (largest first)", "Name (A–Z)", "Age (oldest first)"];
    menu(
        MODES.map(String::from).into(),
        move || MODES[c.sort.get()].into(),
        move |s| {
            if let Some(i) = MODES.iter().position(|&m| m == s) {
                c.sort.set(i);
            }
        },
        160.,
    )
}
fn toolbar(p: Page, m: &Model, c: Controls, wide: bool) -> gui::Div {
    let types: &[&str] = match p {
        Page::Media => &["Photos", "Videos"],
        Page::Duplicates => &["Photos", "Videos", "Documents"],
        Page::Large => &["Videos", "Photos", "Documents", "Archives"],
        Page::Downloads => &["Installers", "Archives"],
        _ => &[],
    };
    let mut labels = vec![(String::new(), format!("All ({})", m.ids.len()))];
    labels.extend(
        types
            .iter()
            .map(|&k| (k.into(), format!("{k} ({})", m.cat(k).0))),
    );
    let row = if wide { flex_row() } else { flex_column() };
    let row = row.gap(9.);
    if p == Page::Media {
        row.child(rest().min_width(95.).child(search(c, p)))
            .child(tabs(c, labels))
            .child(sort(c))
    } else {
        row.child(tabs(c, labels))
            .child(rest().min_width(95.).child(search(c, p)))
            .child(sort(c))
    }
}
fn check_file(state: State, m: &Model, i: usize) -> Element {
    let r = m.index.files[i].clone();
    let id = r.path.display().to_string();
    let keep = m.copies.as_deref().and_then(|v| v.get(&r.path)).cloned();
    appearance::check(move || state.selected.with(|s| s.contains(&id)).into())
        .disabled(!r.path.starts_with(state.dirs.get_untracked().0) || r.modified.is_none())
        .on_change(move |v| select(state, &r, keep.clone(), v))
        .into_element()
}
fn fits(r: &Record, query: &str, filter: &str, old: bool, big: bool) -> bool {
    (filter.is_empty()
        || category(r) == filter
        || (filter == "Other downloads" && !matches!(category(r), "Archives" | "Installers")))
        && (!old || age_days(r) >= 365 * 3)
        && (!big || r.len >= 4_000_000_000)
        && (query.is_empty() || r.path.to_string_lossy().to_lowercase().contains(query))
}
fn filtered(m: &Model, c: Controls) -> Vec<usize> {
    let q = c.q.get_untracked().to_lowercase();
    let filter = c.filter.get_untracked();
    let oldest = c.oldest.get_untracked();
    let big = c.big.get_untracked();
    let loc = c.location.get_untracked();
    let mut ids: Vec<_> = m
        .ids
        .iter()
        .copied()
        .filter(|&i| {
            (loc.is_empty()
                || m.index.files[i]
                    .path
                    .strip_prefix(&m.index.root)
                    .ok()
                    .and_then(|p| p.components().next())
                    .is_some_and(|p| p.as_os_str() == loc.as_str()))
                && fits(&m.index.files[i], &q, &filter, oldest, big)
        })
        .collect();
    match c.sort.get_untracked() {
        1 => ids.sort_by_cached_key(|&i| filename(&m.index.files[i].path).to_lowercase()),
        2 => ids.sort_by_key(|&i| m.index.files[i].modified),
        _ => ids.sort_by_key(|&i| std::cmp::Reverse(m.index.files[i].bytes)),
    }
    ids
}
fn grouped_old(m: &Model, c: Controls, ids: &[usize], mode: usize) -> Element {
    let mut sums = std::collections::BTreeMap::<String, (usize, u64)>::new();
    for &i in ids {
        let r = &m.index.files[i];
        let key = match mode {
            1 => r.path.parent().unwrap_or(&r.path).display().to_string(),
            2 => r
                .path
                .strip_prefix(&m.index.root)
                .ok()
                .and_then(|p| p.components().next())
                .map_or_else(
                    || m.index.root.display().to_string(),
                    |p| p.as_os_str().to_string_lossy().into_owned(),
                ),
            _ => category(r).to_owned(),
        };
        let entry = sums.entry(key).or_default();
        entry.0 += 1;
        entry.1 += r.bytes;
    }
    let mut sums: Vec<_> = sums.into_iter().collect();
    sums.sort_by_key(|(_, t)| std::cmp::Reverse(t.1));
    let mut rows = flex_column().gap(2.);
    let limit = c.limit.get_untracked();
    let count = sums.len();
    for (key, (n, b)) in sums.into_iter().take(limit) {
        rows = rows.child(
            flex_row()
                .height(42.)
                .gap(10.)
                .border_bottom(1.)
                .border_color(hex(LINE))
                .child(ink(
                    if mode == 3 { Icon::File } else { Icon::Folder },
                    BLUE,
                    20.,
                ))
                .child(rest().child(title(key, 15.)))
                .child(hint(format!("{n} files")))
                .child(title(bytes(b), 15.)),
        );
    }
    if count > limit {
        rows = rows.child(chip("Show more", false, move || {
            c.limit.update(|n| *n += 50)
        }))
    }
    card()
        .height(pct(100.))
        .padding(13.)
        .child(scroll_area().height(pct(100.)).child(rows))
        .into_element()
}
fn refine(m: &Model, c: Controls) -> gui::Div {
    let mut v = card()
        .padding(14.)
        .gap(8.)
        .child(title("Refine Old Files", 19.))
        .child(hint("Minimum age"))
        .child(clickable(
            flex_row()
                .height(36.)
                .padding_left(9.)
                .radius(7.)
                .background(hex(0x30364e))
                .child(live(
                    move || {
                        if c.oldest.get() {
                            "Over 3 years  ⌄".into()
                        } else {
                            "Over 1 year  ⌄".into()
                        }
                    },
                    14.,
                )),
            move || c.oldest.update(|b| *b = !*b),
        ))
        .child(hint("File size"))
        .child(clickable(
            flex_row()
                .height(36.)
                .padding_left(9.)
                .background(hex(0x30364e))
                .radius(7.)
                .child(live(
                    move || {
                        if c.big.get() {
                            "4 GB and larger  ⌄".into()
                        } else {
                            "Any size  ⌄".into()
                        }
                    },
                    14.,
                )),
            move || c.big.update(|b| *b = !*b),
        ))
        .child(title("File types", 16.));
    for (&key, &(_, b)) in &m.cats {
        let (g, col) = pict(key);
        v = v.child(clickable(
            flex_row()
                .height(34.)
                .gap(8.)
                .child(ink(g, col, 19.))
                .child(rest().child(label(key, 15.)))
                .child(hint(bytes(b))),
            move || c.set_filter(key.into()),
        ))
    }
    let mut folders = std::collections::BTreeMap::<String, u64>::new();
    for &i in &m.ids {
        let r = &m.index.files[i];
        if let Some(f) = r
            .path
            .strip_prefix(&m.index.root)
            .ok()
            .and_then(|p| p.components().next())
        {
            *folders
                .entry(f.as_os_str().to_string_lossy().into_owned())
                .or_default() += r.bytes;
        }
    }
    v = v
        .child(div().height(1.).background(hex(LINE)))
        .child(title("Location", 16.));
    let mut folders: Vec<_> = folders.into_iter().collect();
    folders.sort_by_key(|t| std::cmp::Reverse(t.1));
    for (folder, b) in folders.into_iter().take(5) {
        let path = folder.clone();
        v = v.child(clickable(
            flex_row()
                .height(29.)
                .gap(7.)
                .child(ink(Icon::Folder, MUTED, 15.))
                .child(rest().child(hint(folder)))
                .child(hint(bytes(b))),
            move || c.location.set(path.clone()),
        ))
    }
    v.child(chip("Reset filters", false, move || c.clear_filters()))
}
fn filtered_empty(c: Controls) -> gui::Div {
    card()
        .height(pct(100.))
        .padding(20.)
        .gap(9.)
        .align_items(Align::Center)
        .justify_content(Justify::Center)
        .child(ink(Icon::Search, MUTED, 22.))
        .child(title("No matches for these filters", 16.))
        .child(
            button(ButtonVariant::Outline, ButtonSize::Sm)
                .child("Clear filters")
                .on_click(move |_| c.clear_filters()),
        )
}

fn category_empty(state: State, page: Page, m: &Model) -> Element {
    let name = match page {
        Page::Large => "No files larger than 1 GB".to_string(),
        Page::Old => "No files older than one year".into(),
        Page::Media => "No photos or videos found".into(),
        Page::Duplicates => "No identical files found".into(),
        _ => format!("No {} found", page.title().to_lowercase()),
    };
    let mut pane = card()
        .height(pct(100.))
        .padding(20.)
        .gap(9.)
        .align_items(Align::Center)
        .justify_content(Justify::Center)
        .child(ink(page.glyph(), MUTED, 24.))
        .child(title(name, 18.))
        .child(hint(format!("Scanned {}", m.index.root.display())));
    if m.index.skipped > 0 {
        pane = pane.child(hint(format!(
            "{} entries could not be scanned.",
            m.index.skipped
        )));
    }
    pane.child(
        button(ButtonVariant::Outline, ButtonSize::Sm)
            .child("Change scan folder")
            .on_click(move |_| Page::Settings.open(state)),
    )
    .into_element()
}
pub(super) fn layout(
    state: State,
    p: Page,
    m: Arc<Model>,
    c: Controls,
    width: i32,
    expanded: bool,
) -> Element {
    if m.ids.is_empty() {
        return category_empty(state, p, &m);
    }
    let wide = width >= 1040;
    if !wide {
        let data = m.clone();
        let list = dynamic_view(
            move || {
                (
                    c.q.get(),
                    c.filter.get(),
                    c.sort.get(),
                    c.limit.get(),
                    c.focus.get(),
                )
            },
            move |_| {
                let ids = filtered(&data, c);
                if ids.is_empty() {
                    return filtered_empty(c).into_element();
                }
                if p == Page::Duplicates {
                    duplicate_table(
                        state,
                        &data,
                        c,
                        &ids,
                        c.focus.get_untracked().or(ids.first().copied()),
                    )
                } else {
                    file_table(state, p, data.clone(), c, &ids, false)
                }
            },
        );
        return flex_column()
            .height(pct(100.))
            .gap(7.)
            .child(title(
                format!("{} files  ·  {}", m.ids.len(), bytes(m.total)),
                17.,
            ))
            .child(toolbar(p, &m, c, false))
            .child(rest().min_height(0.).child(list))
            .into_element();
    }
    if p == Page::Apps {
        return apps(state, m, c, width, expanded);
    }
    let mut body = flex_column().height(pct(100.)).min_height(0.).gap(12.);
    if expanded && matches!(p, Page::Media | Page::Downloads) {
        let down = p == Page::Downloads;
        let name = if down { "Downloads" } else { "Local Disk" };
        body = body.child(strip(
            if down { Icon::Download } else { Icon::Layers },
            BLUE,
            name,
            m.index.root.display().to_string(),
            m.total,
            state.disk.get_untracked().0,
            format!("{} files", m.ids.len()),
        ));
    }
    if expanded {
        body = body.child(summary(p, &m, c, width));
    }
    let special = p == Page::Downloads || p == Page::Old;
    if !special {
        body = body.child(toolbar(p, &m, c, wide))
    }
    if p == Page::Large {
        let mut folders = std::collections::BTreeSet::new();
        for &i in &m.ids {
            if let Some(top) = m.index.files[i]
                .path
                .strip_prefix(&m.index.root)
                .ok()
                .and_then(|p| p.components().next())
            {
                folders.insert(top.as_os_str().to_string_lossy().into_owned());
            }
        }
        let mut locations = vec!["All locations".to_owned()];
        locations.extend(folders);
        let mut types = vec!["All types".to_owned()];
        types.extend(m.cats.keys().map(|s| s.to_string()));
        body = body.child(
            flex_row()
                .gap(12.)
                .child(hint("Size"))
                .child(menu(
                    vec!["> 1 GB".into(), "≥ 4 GB".into()],
                    move || {
                        if c.big.get() {
                            "≥ 4 GB".into()
                        } else {
                            "> 1 GB".into()
                        }
                    },
                    move |s| c.big.set(s == "≥ 4 GB"),
                    100.,
                ))
                .child(hint("Type"))
                .child(menu(
                    types,
                    move || {
                        let f = c.filter.get();
                        if f.is_empty() { "All types".into() } else { f }
                    },
                    move |s| c.set_filter(if s == "All types" { String::new() } else { s }),
                    137.,
                ))
                .child(hint("Location"))
                .child(menu(
                    locations,
                    move || {
                        let f = c.location.get();
                        if f.is_empty() {
                            "All locations".into()
                        } else {
                            f
                        }
                    },
                    move |s| {
                        c.location.set(if s == "All locations" {
                            String::new()
                        } else {
                            s
                        })
                    },
                    165.,
                )),
        );
    }
    let old_tab = Signal::new(0usize);
    let index = m.clone();
    let view = dynamic_view(
        move || {
            (
                c.q.get(),
                c.filter.get(),
                c.sort.get(),
                c.oldest.get(),
                c.big.get(),
                c.location.get(),
            )
        },
        move |_| {
            let ids = Arc::new(filtered(&index, c));
            if ids.is_empty() {
                gui::component::on_mounted(move || c.inspected.set(None));
                return filtered_empty(c).into_element();
            }
            let current = index.clone();
            dynamic_view(
                move || (c.focus.get(), c.limit.get(), old_tab.get()),
                move |(focus, _, mode)| {
                    if p == Page::Old && *mode > 0 {
                        return grouped_old(&current, c, &ids, *mode);
                    }
                    let f = focus
                        .filter(|i| ids.contains(i))
                        .or_else(|| ids.first().copied());
                    if p == Page::Large {
                        let path = f.map(|i| current.index.files[i].path.clone());
                        gui::component::on_mounted(move || c.inspected.set(path));
                    }
                    let table = if p == Page::Duplicates {
                        duplicate_table(state, &current, c, &ids, f)
                    } else {
                        file_table(state, p, current.clone(), c, &ids, wide)
                    };
                    if wide
                        && matches!(
                            p,
                            Page::Media | Page::Duplicates | Page::Large | Page::Kind(_)
                        )
                    {
                        let w = ((width as f32 - 316.)
                            * match p {
                                Page::Duplicates => 0.303,
                                Page::Media => 0.307,
                                _ => 0.275,
                            })
                        .min(430.);
                        hrow()
                            .height(pct(100.))
                            .child(rest().min_height(0.).child(table))
                            .child(flex_column().width(w).child(inspector(p, &current, f, w)))
                            .into_element()
                    } else {
                        table
                    }
                },
            )
            .into_element()
        },
    );
    if special {
        let heading = if p == Page::Old {
            flex_column()
                .gap(9.)
                .child(
                    flex_row()
                        .gap(12.)
                        .child(chart_tabs(
                            &["Files", "Folders", "By Location", "By Type"],
                            old_tab,
                        ))
                        .child(rest().child(search(c, p))),
                )
                .child(
                    flex_row()
                        .gap(10.)
                        .child(rest().child(title(
                            format!("{} items ({})", m.ids.len(), bytes(m.total)),
                            18.,
                        )))
                        .child(hint("Sort by"))
                        .child(sort(c)),
                )
        } else {
            flex_column()
                .gap(8.)
                .child(title(format!("Downloads  ({} items)", m.ids.len()), 20.))
                .child(toolbar(p, &m, c, wide))
        };
        let right = rest()
            .min_height(0.)
            .gap(10.)
            .child(heading)
            .child(rest().min_height(0.).child(view));
        if !wide {
            return body.child(right).into_element();
        }
        let w = ((width as f32 - 316.) * if p == Page::Old { 0.216 } else { 0.293 }).min(390.);
        let left = if p == Page::Old {
            refine(&m, c)
        } else {
            let parts = dl_parts(&m);
            let modes = Signal::new(0usize);
            let types = m.clone();
            let chart_parts = parts.clone();
            let mut v = card()
                .padding(12.)
                .gap(12.)
                .child(chart_tabs(&["Space Breakdown", "File Types"], modes))
                .child(div().height(w - 28.).child(dynamic_view(
                    move || modes.get(),
                    move |tab| {
                        if *tab == 0 {
                            return disk_chart(
                                &chart_parts,
                                w - 28.,
                                "Downloads",
                                &[],
                                |_, kind| appearance::file_icon(kind, 24.),
                            )
                            .into_element();
                        }
                        let mut types_map = std::collections::BTreeMap::<String, u64>::new();
                        for &i in &types.ids {
                            let r = &types.index.files[i];
                            *types_map.entry(ext(&r.path)).or_default() += r.bytes;
                        }
                        let mut v: Vec<_> = types_map.into_iter().collect();
                        v.sort_by_key(|x| std::cmp::Reverse(x.1));
                        ranking(v.into_iter().map(|(k, v)| (k, bytes(v))))
                    },
                )))
                .child(title("Review Recommendations", 18.));
            for (name, _, col) in parts {
                let name = if name == "Other" {
                    "Other downloads".into()
                } else {
                    name
                };
                v = v.child(clickable(
                    flex_row()
                        .gap(9.)
                        .height(36.)
                        .child(ink(Icon::FolderSearch, col, 19.))
                        .child(hint(format!("Review {}", name.to_lowercase()))),
                    move || c.set_filter(name.clone()),
                ))
            }
            v
        };
        body = body.child(weight(hrow().child(left.width(w)).child(right), 1.).min_height(0.));
    } else {
        body = body.child(rest().min_height(0.).child(view))
    }
    body.into_element()
}
