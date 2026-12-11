use super::*;

pub(super) fn file_table(
    state: State,
    p: Page,
    m: Arc<Model>,
    c: Controls,
    ids: &[usize],
    wide: bool,
) -> Element {
    let old = p == Page::Old;
    let media = p == Page::Media;
    let down = p == Page::Downloads;
    let count = ids.len();
    let limit = c.limit.get_untracked();
    let available: Arc<Vec<_>> = Arc::new(
        ids.iter()
            .copied()
            .filter(|&i| {
                m.index.files[i].modified.is_some()
                    && m.index.files[i]
                        .path
                        .starts_with(&state.dirs.get_untracked().0)
            })
            .collect(),
    );
    let target = available.clone();
    let index = m.index.clone();
    let copies = m.copies.clone();
    let empty = available.is_empty();
    let tick = appearance::check({
        let idx = m.index.clone();
        move || {
            state.selected.with(|s| {
                appearance::selection(
                    available
                        .iter()
                        .map(|&i| s.contains(idx.files[i].path.to_string_lossy().as_ref())),
                )
            })
        }
    })
    .disabled(empty)
    .on_change(move |on| batch(state, &index, &target, copies.as_deref(), on));
    let mut hdr = flex_row()
        .height(34.)
        .padding_left(14.)
        .padding_right(14.)
        .gap(9.)
        .child(tick)
        .child(rest().flex_grow(1.65).child(hint("Name")))
        .child(
            div()
                .width(82.)
                .child(hint(if old { "Age" } else { "Size ↓" })),
        );
    if wide && media {
        hdr = hdr
            .child(rest().child(hint("Type")))
            .child(rest().child(hint("Modified")))
    } else if wide {
        hdr = hdr
            .child(rest().flex_grow(0.70).child(hint(if old {
                "Size"
            } else if down || media {
                "Type"
            } else {
                "% of disk"
            })))
            .child(rest().child(hint("Location")))
    }
    let mut rows = flex_column();
    let top = ids.first().map_or(1, |&i| m.index.files[i].bytes).max(1);
    let disk = state.disk.get_untracked().0;
    for (visible_row, &i) in ids.iter().take(limit).enumerate() {
        let r = &m.index.files[i];
        let cat = category(r);
        let (g, color) = pict(cat);
        let path = r.path.clone();
        let folder = path.parent().unwrap_or(&path).display().to_string();
        let first = ids.first().copied();
        let mut row = flex_row()
            .padding_left(13.)
            .padding_right(12.)
            .gap(9.)
            .height(if media {
                51.
            } else if down {
                42.
            } else {
                37.
            })
            .flex_shrink(0.)
            .border_top(1.)
            .border_color(hex(0x32394c))
            .background(move || {
                if c.focus.get().or(first) == Some(i) {
                    hex(0x453968)
                } else {
                    Color::TRANSPARENT
                }
            })
            .child(check_file(state, &m, i));
        let mut name = flex_row()
            .gap(9.)
            .min_width(0.)
            .flex_grow(1.65)
            .flex_basis(0.);
        if media && visible_row < 12 {
            name = name.child(preview::picture(r, 72., 38., false))
        } else {
            name = name.child(appearance::file_icon(cat, 25.))
        }
        name = name.child(rest().child(label(filename(&path), 15.).truncate(true)));
        row = row
            .child(clickable(name, move || c.focus.set(Some(i))))
            .child(div().width(82.).child(if old {
                flex_row()
                    .radius(13.)
                    .background(hex(0x64405b))
                    .justify_content(Justify::Center)
                    .child(label(age(r), 13.))
            } else {
                flex_row().child(label(bytes(r.bytes), 14.))
            }));
        if wide && media {
            row = row
                .child(rest().child(ink(g, color, 18.)))
                .child(rest().child(hint(age(r))));
        } else if wide {
            let detail = if old {
                flex_column().child(label(bytes(r.bytes), 14.))
            } else if down || media {
                flex_column().child(label(cat, 13.).text_color(hex(color)))
            } else {
                let denominator = if disk == 0 { m.total.max(1) } else { disk };
                flex_row()
                    .gap(5.)
                    .child(rest().child(bar(
                        &[(r.bytes, PURPLE), (top.saturating_sub(r.bytes), LINE)],
                        9.,
                    )))
                    .child(label(
                        format!("{:.1}%", 100. * r.bytes as f64 / denominator as f64),
                        12.,
                    ))
            };
            row = row
                .child(weight(detail, 0.70))
                .child(clickable(rest().child(hint(folder)), move || {
                    access::reveal(&path)
                }));
        }
        if !wide {
            let path = r.path.clone();
            row = row.child(clickable(
                flex_row()
                    .padding(5.)
                    .child(ink(Icon::FolderSearch, BLUE, 18.)),
                move || access::reveal(&path),
            ));
        }
        rows = rows.child(row);
    }
    if count == 0 {
        rows = rows.child(hint("No files match these filters."))
    }
    if count > limit {
        rows = rows.child(chip("Show more", false, move || {
            c.limit.update(|n| *n += 50)
        }))
    }
    card()
        .height(pct(100.))
        .child(hdr)
        .child(
            rest()
                .min_height(0.)
                .child(scroll_area().height(pct(100.)).child(rows)),
        )
        .child(div().padding(8.).child(hint(format!(
            "{count} files  ·  {}",
            bytes(ids.iter().map(|&i| m.index.files[i].bytes).sum())
        ))))
        .into_element()
}
pub(super) fn inspector(p: Page, m: &Model, id: Option<usize>, width: f32) -> Element {
    let Some(i) = id else {
        return card()
            .padding(16.)
            .child(hint("Select a file to inspect it."))
            .into_element();
    };
    let r = &m.index.files[i];
    let cat = category(r);

    let path = r.path.clone();
    let mut hero = div()
        .height((width * 0.54).clamp(110., 222.))
        .child(preview::picture(
            r,
            width - 30.,
            (width * 0.54).clamp(110., 222.),
            true,
        ));
    if r.kind == 0 {
        let movie = path.clone();
        hero = hero.child(clickable(
            flex_row()
                .position(Position::Absolute)
                .inset(0.)
                .justify_content(Justify::Center)
                .child(
                    flex_row()
                        .size(43.)
                        .justify_content(Justify::Center)
                        .radius(22.)
                        .border(1.4)
                        .border_color(hex(0xeaeafa))
                        .background(hex(0x121625).opacity(0.79))
                        .child(label("▶", 20.)),
                ),
            move || {
                #[cfg(target_os = "macos")]
                {
                    let _ = std::process::Command::new("/usr/bin/qlmanage")
                        .arg("-p")
                        .arg(&movie)
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                }
                #[cfg(not(target_os = "macos"))]
                access::reveal(&movie);
            },
        ));
    }
    let mut panel = flex_column().padding(12.).gap(8.).child(hero).child(
        flex_row()
            .gap(8.)
            .child(appearance::file_icon(cat, 29.))
            .child(
                rest()
                    .child(title(filename(&path), 18.))
                    .child(hint(format!("{}  ·  {}", bytes(r.bytes), cat))),
            ),
    );
    if p != Page::Duplicates {
        panel = panel
            .child(meta("Kind", ext(&path).to_uppercase()))
            .child(meta("Size on disk", bytes(r.bytes)))
            .child(meta("Modified", age(r)))
            .child(preview::metadata(r))
            .child(label(path.display().to_string(), 14.).text_color(hex(MUTED)));
    }
    if p == Page::Duplicates {
        if let Some(keep) = m.copies.as_deref().and_then(|c| c.get(&path)) {
            if let Some((_, items)) = m.groups.iter().find(|(k, _)| k == keep) {
                panel = panel
                    .child(title("This Duplicate Set", 18.))
                    .child(meta("Total files",(items.len()+1).to_string()))
                    .child(meta("Original (protected)", "1"))
                    .child(meta("Copies", items.len().to_string()))
                    .child(meta(
                        "Reclaimable space",
                        bytes(items.iter().map(|&j| m.index.files[j].bytes).sum()),
                    )).child(card().padding(11.).gap(4.).child(title("How it works",15.)).child(label("One original stays protected. Review the copies before removing them.",14.)))
            }
        }
    }
    let panel = panel.child(clickable(
        flex_row()
            .height(34.)
            .gap(8.)
            .child(ink(Icon::FolderSearch, BLUE, 18.))
            .child(label("Reveal in folder", 14.)),
        move || access::reveal(&path),
    ));
    card()
        .height(pct(100.))
        .child(scroll_area().height(pct(100.)).child(panel))
        .into_element()
}

pub(super) fn duplicate_table(
    state: State,
    m: &Model,
    c: Controls,
    ids: &[usize],
    focus: Option<usize>,
) -> Element {
    let mut rows = flex_column().gap(7.);
    let mut found = 0;
    let lookup: std::collections::HashSet<_> = ids.iter().copied().collect();
    let mut seen = std::collections::HashSet::new();
    for &i in ids {
        let Some(keep) = m
            .copies
            .as_ref()
            .and_then(|t| t.get(&m.index.files[i].path))
        else {
            continue;
        };
        if !seen.insert(keep) {
            continue;
        }
        found += 1;
        if found > c.limit.get_untracked() {
            break;
        }
        let group = &m.groups[m.group_for_keeper[keep]];
        let visible: Vec<_> = group
            .1
            .iter()
            .copied()
            .filter(|j| lookup.contains(j))
            .collect();
        let r = &m.index.files[i];

        let active = focus.is_some_and(|f| group.1.contains(&f));
        let mut box_ =
            card()
                .padding(9.)
                .gap(4.)
                .border_color(hex(if active { PURPLE } else { LINE }));
        let checked = visible.clone();
        let index = m.index.clone();
        let copies = m.copies.clone();
        let idx = index.clone();
        box_ =
            box_.child(
                flex_row()
                    .gap(10.)
                    .child(
                        appearance::check(move || {
                            state.selected.with(|s| {
                                appearance::selection(checked.iter().map(|&j| {
                                    s.contains(idx.files[j].path.to_string_lossy().as_ref())
                                }))
                            })
                        })
                        .on_change(move |on| batch(state, &index, &visible, copies.as_deref(), on)),
                    )
                    .child(appearance::file_icon(category(r), 34.))
                    .child(clickable(
                        rest().child(title(filename(keep), 16.)).child(hint(format!(
                            "{} identical files  ·  {} each",
                            group.1.len() + 1,
                            bytes(r.len)
                        ))),
                        move || c.focus.set(Some(i)),
                    ))
                    .child(
                        label(
                            format!(
                                "Reclaimable: {}",
                                bytes(group.1.iter().map(|&j| m.index.files[j].bytes).sum())
                            ),
                            14.,
                        )
                        .text_color(hex(GREEN)),
                    ),
            );
        if active {
            box_ = box_.child(
                flex_row()
                    .padding(7.)
                    .gap(10.)
                    .radius(6.)
                    .background(hex(0x253d38))
                    .child(ink(Icon::BadgeCheck, GREEN, 20.))
                    .child(title("Original (protected)", 14.))
                    .child(rest().child(hint(keep.display().to_string()))),
            );
            for &j in group
                .1
                .iter()
                .filter(|j| lookup.contains(j))
                .take(c.limit.get_untracked())
            {
                box_ = box_.child(
                    flex_row()
                        .gap(9.)
                        .height(32.)
                        .child(check_file(state, m, j))
                        .child(hint("Copy"))
                        .child(rest().child(hint(m.index.files[j].path.display().to_string())))
                        .child(hint(bytes(m.index.files[j].bytes))),
                );
            }
            if group.1.len() > c.limit.get_untracked() {
                box_ = box_.child(chip("Show more copies", false, move || {
                    c.limit.update(|n| *n += 50)
                }))
            }
        }
        rows = rows.child(box_);
    }
    if found == 0 {
        rows = rows.child(hint("No verified duplicate sets match."))
    }
    if found > c.limit.get_untracked() {
        rows = rows.child(chip("Show more sets", false, move || {
            c.limit.update(|n| *n += 50)
        }))
    }
    scroll_area().height(pct(100.)).child(rows).into_element()
}
