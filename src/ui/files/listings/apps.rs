use super::*;

fn app_icon(path: &Path, record: &Record, sz: f32) -> Element {
    let mut bundle = record.clone();
    bundle.path = path.to_owned();
    preview::picture(&bundle, sz, sz, false)
}
pub(super) fn apps(
    state: State,
    m: Arc<Model>,
    c: Controls,
    width: i32,
    expanded: bool,
) -> Element {
    let mut parts = Vec::new();
    let mut subparts = Vec::new();
    let mut others = 0;
    let colors = [PURPLE, BLUE, 0x41b66e, GOLD, 0xf28e43];
    for (i, (app, ids)) in m.groups.iter().enumerate() {
        let size = ids.iter().map(|&j| m.index.files[j].bytes).sum();
        if i < 5 {
            let mut pieces = Vec::new();
            for &j in ids {
                if pieces.len() < 13 {
                    pieces.push(m.index.files[j].bytes)
                } else {
                    pieces[12] += m.index.files[j].bytes
                }
            }
            subparts.push(pieces);
            parts.push((
                filename(app).trim_end_matches(".app").to_string(),
                size,
                colors[i],
            ))
        } else {
            others += size
        }
    }
    if others > 0 {
        parts.push(("Other Apps".into(), others, PINK))
    }
    let diameter = Signal::new(0u32);
    let mode = Signal::new(0usize);
    let by_type = m.clone();
    let chart = weight(
        card()
            .padding(12.)
            .gap(10.)
            .child(chart_tabs(&["App Space", "File Types", "Modified"], mode))
            .child(
                rest()
                    .min_height(0.)
                    .on_measured(move |layout| {
                        let bounds = layout.bounds;
                        diameter
                            .set(bounds.width.min(bounds.height).min(406.).max(0.).floor() as u32);
                    })
                    .child(dynamic_view(
                        move || (mode.get(), diameter.get()),
                        move |(tab, dia)| {
                            if *tab == 0 {
                                if *dia < 64 {
                                    return hint("See Apps by Size for details.").into_element();
                                }
                                return flex_column()
                                    .height(pct(100.))
                                    .justify_content(Justify::Center)
                                    .align_items(Align::Center)
                                    .child(disk_chart(
                                        &parts,
                                        *dia as f32,
                                        "Apps",
                                        &subparts,
                                        |i, _| {
                                            if i < 5 {
                                                let (path, files) = &by_type.groups[i];
                                                app_icon(path, &by_type.index.files[files[0]], 25.)
                                            } else {
                                                appearance::file_icon("Apps", 25.)
                                            }
                                        },
                                    ))
                                    .into_element();
                            }
                            if *tab == 1 {
                                let mut types = std::collections::BTreeMap::<String, u64>::new();
                                for &i in &by_type.ids {
                                    let f = &by_type.index.files[i];
                                    *types.entry(ext(&f.path)).or_default() += f.bytes;
                                }
                                let mut v: Vec<_> = types.into_iter().collect();
                                v.sort_by_key(|t| std::cmp::Reverse(t.1));
                                ranking(v.into_iter().take(50).map(|(k, v)| {
                                    (
                                        if k.is_empty() {
                                            "No extension".into()
                                        } else {
                                            k
                                        },
                                        bytes(v),
                                    )
                                }))
                            } else {
                                let mut recent: Vec<_> = by_type
                                    .groups
                                    .iter()
                                    .filter_map(|(app, ids)| {
                                        let f = ids
                                            .iter()
                                            .map(|&i| &by_type.index.files[i])
                                            .max_by_key(|r| r.modified)?;
                                        Some((f.modified, filename(app), age(f)))
                                    })
                                    .collect();
                                recent.sort_by_key(|t| std::cmp::Reverse(t.0));
                                ranking(
                                    recent
                                        .into_iter()
                                        .take(50)
                                        .map(|(_, name, age)| (name, age)),
                                )
                            }
                        },
                    )),
            ),
        0.585,
    );
    let top = flex_row()
        .gap(12.)
        .child(rest().child(title(
            format!("Apps by Size  ({} apps)", m.groups.len()),
            20.,
        )))
        .child(rest().child(search(c, Page::Apps)));
    let list = m.clone();
    let table = dynamic_view(
        move || (c.q.get(), c.limit.get()),
        move |(q, limit)| {
            let mut rows = flex_column();
            let mut shown = 0;
            for (i, (path, ids)) in list
                .groups
                .iter()
                .enumerate()
                .filter(|(_, v)| filename(&v.0).to_lowercase().contains(&q.to_lowercase()))
                .take(*limit)
            {
                shown += 1;
                let size = ids.iter().map(|&j| list.index.files[j].bytes).sum();
                rows = rows.child(clickable(
                    flex_row()
                        .height(33.)
                        .padding_left(7.)
                        .gap(10.)
                        .border_top(1.)
                        .border_color(hex(LINE))
                        .background(move || {
                            if c.focus.get().unwrap_or(0) == i {
                                hex(0x483b70)
                            } else {
                                Color::TRANSPARENT
                            }
                        })
                        .child(if i < 9 {
                            app_icon(path, &list.index.files[ids[0]], 24.)
                        } else {
                            ink(Icon::Layers, BLUE, 22.)
                        })
                        .child(rest().child(title(filename(path), 15.)))
                        .child(hint(format!("{} files", ids.len())))
                        .child(title(bytes(size), 15.))
                        .child(ink(Icon::ChevronRight, MUTED, 15.)),
                    move || c.focus.set(Some(i)),
                ));
            }
            if shown == 0 {
                return filtered_empty(c);
            }
            if shown == *limit && list.groups.len() > *limit {
                rows = rows.child(chip("Show more apps", false, move || {
                    c.limit.update(|n| *n += 50)
                }))
            }
            rows
        },
    );
    let detail = m.clone();
    let info = dynamic_view(
        move || (c.focus.get(), c.limit.get()),
        move |(focus, limit)| {
            let Some((path, ids)) = detail.groups.get(focus.unwrap_or(0)) else {
                return hint("No application files in this scan.").into_element();
            };
            let folder = path.clone();
            let mut list = flex_column();
            for &i in ids.iter().take(c.limit.get_untracked()) {
                let r = &detail.index.files[i];
                list = list.child(
                    flex_row()
                        .gap(8.)
                        .height(32.)
                        .child(check_file(state, &detail, i))
                        .child(ink(Icon::File, BLUE, 16.))
                        .child(rest().child(hint(filename(&r.path))))
                        .child(hint(bytes(r.bytes))),
                )
            }
            if ids.len() > *limit {
                list = list.child(chip("Show more files", false, move || {
                    c.limit.update(|n| *n += 50)
                }))
            }
            flex_column()
                .height(pct(100.))
                .gap(6.)
                .min_height(0.)
                .child(
                    flex_row()
                        .gap(10.)
                        .child(app_icon(path, &detail.index.files[ids[0]], 46.))
                        .child(
                            rest()
                                .child(title(filename(path), 20.))
                                .child(hint(path.display().to_string())),
                        )
                        .child(chip("Reveal", false, move || access::reveal(&folder))),
                )
                .child(title("Contents", 15.))
                .child(
                    rest()
                        .min_height(0.)
                        .child(scroll_area().height(pct(100.)).child(list)),
                )
                .into_element()
        },
    );
    let right = rest()
        .gap(9.)
        .child(weight(
            card().padding(12.).gap(6.).child(top).child(
                rest()
                    .min_height(0.)
                    .child(scroll_area().height(pct(100.)).child(table)),
            ),
            1.,
        ))
        .child(weight(card().padding(12.).child(info), 1.));
    let mut cleanup = card().padding(12.).gap(4.).child(
        flex_row()
            .gap(8.)
            .child(ink(Icon::Sparkles, GOLD, 22.))
            .child(title("Cleanup Opportunities (App Data)", 19.)),
    );
    for g in [catalog::SYSTEM, catalog::APPS, catalog::INSTALLERS] {
        let (name, glyph, col) = look(g);
        cleanup = cleanup.child(clickable(
            flex_row()
                .height(32.)
                .gap(12.)
                .border_top(1.)
                .border_color(hex(LINE))
                .child(ink(glyph, col, 20.))
                .child(rest().child(label(name, 15.)))
                .child(live(move || bytes(state.group_total(Some(g))), 14.))
                .child(ink(Icon::ChevronRight, MUTED, 16.)),
            move || {
                state.browse.set(None);
                state.group.set(Some(g));
                state.filter.set(None)
            },
        ))
    }
    let side = if width >= 1040 {
        hrow()
    } else {
        flex_column().gap(10.)
    };
    let mut body = flex_column().height(pct(100.)).gap(10.);
    if expanded {
        body = body.child(strip(
            Icon::Layers,
            BLUE,
            "App Storage",
            "Apps and related data on this disk".into(),
            m.total,
            state.disk.get_untracked().0,
            format!("{} free", bytes(state.disk.get_untracked().1)),
        ));
    }
    body.child(weight(side.child(chart).child(right), 1.).min_height(0.))
        .child(cleanup)
        .into_element()
}
