use super::*;
use crate::explore::Entry;
use crate::inventory;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Default, Clone, PartialEq)]
struct PartialTotals {
    folders: HashMap<std::ffi::OsString, u64>,
    types: HashMap<std::ffi::OsString, u64>,
}

#[derive(Clone, Copy)]
pub(super) struct Explorer {
    jobs: Signal<Option<gui::Sender<Option<PathBuf>>>>,
    pub active: Signal<bool>,
    pub(super) root: Signal<PathBuf>,
    pub(super) inventory: Signal<Option<Arc<inventory::Inventory>>>,
    pub(super) copies: Signal<Option<Arc<std::collections::BTreeMap<PathBuf, PathBuf>>>>,
    pub(super) verifying: Signal<bool>,
    pub(super) indexing: Signal<bool>,
    pub(super) discovered: Signal<Vec<Arc<inventory::Record>>>,
    verify_after_scan: Signal<bool>,
    totals: Signal<PartialTotals>,
    choosing: Signal<bool>,
    folder_input: Signal<String>,
    tree: Signal<Option<Arc<Entry>>>,
    branch: Signal<Vec<usize>>,
    limit: Signal<usize>,
    volume: Signal<Option<(u64, u64)>>,
    pub(super) status: Signal<String>,
    revision: Signal<u64>,
    generation: Signal<Arc<AtomicU64>>,
}

impl Explorer {
    pub fn new() -> Self {
        let state = Self {
            jobs: Signal::new(None),
            active: Signal::new(false),
            inventory: Signal::new(None),
            copies: Signal::new(None),
            verifying: Signal::new(false),
            indexing: Signal::new(false),
            discovered: Signal::new(Vec::new()),
            verify_after_scan: Signal::new(false),
            totals: Signal::new(PartialTotals::default()),
            root: Signal::new(PathBuf::new()),
            choosing: Signal::new(false),
            folder_input: Signal::new(String::new()),
            tree: Signal::new(None),
            branch: Signal::new(vec![]),
            limit: Signal::new(50),
            volume: Signal::new(None),
            status: Signal::new(String::new()),
            revision: Signal::new(0),
            generation: Signal::new(Arc::new(AtomicU64::new(0))),
        };
        let jobs = gui::mailbox(move |root| match root {
            Some(path) => state.start_load(path),
            None => state.start_verifying(),
        });
        state.jobs.update(|v| *v = Some(jobs));
        state
    }
    pub fn open(self, state: State) {
        self.active.set(true);
        state.browse.set(None);
        if self.root.get_untracked().as_os_str().is_empty() {
            self.load(state.dirs.get_untracked().1);
        }
    }
    pub fn leave(self) {
        self.active.set(false);
    }

    pub fn invalidate(self) {
        self.generation
            .get_untracked()
            .fetch_add(1, Ordering::Relaxed);
        self.indexing.set(false);
        self.discovered.set(Vec::new());
        self.verify_after_scan.set(false);
        self.totals.set(PartialTotals::default());
        self.root.set(PathBuf::new());
        self.tree.set(None);
        self.inventory.update(|i| *i = None);
        self.copies.set(None);
        self.verifying.set(false);
    }

    pub(super) fn verify(self) {
        self.jobs.with_untracked(|j| {
            if let Some(j) = j {
                j.send(None).ok();
            }
        });
    }
    pub(super) fn load(self, root: PathBuf) {
        self.jobs.with_untracked(|j| {
            if let Some(j) = j {
                j.send(Some(root)).ok();
            }
        });
    }
    fn start_verifying(self) {
        let Some(index) = self.inventory.get_untracked() else {
            self.verify_after_scan.set(self.indexing.get_untracked());
            return;
        };
        if self.verifying.get_untracked() || self.copies.with_untracked(Option::is_some) {
            return;
        }
        self.verifying.set(true);
        let token = self.generation.get_untracked();
        let run = token.load(Ordering::Relaxed);
        let worker = token.clone();
        gui::spawn(
            move |cancel| {
                inventory::duplicates(&index.files, &|| {
                    cancel.is_cancelled() || worker.load(Ordering::Relaxed) != run
                })
            },
            move |copies| {
                if token.load(Ordering::Relaxed) == run {
                    self.copies.set(Some(Arc::new(copies)));
                    self.verifying.set(false);
                }
            },
        );
    }

    pub(super) fn live_breakdown(self, folders: bool) -> Element {
        let rows = dynamic_view(
            move || {
                self.totals.with(|totals| {
                    let sums = if folders {
                        &totals.folders
                    } else {
                        &totals.types
                    };
                    let mut rows: Vec<_> = sums.iter().collect();
                    rows.sort_unstable_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                    rows.into_iter()
                        .take(50)
                        .map(|(name, bytes)| (name.clone(), *bytes))
                        .collect::<Vec<_>>()
                })
            },
            move |rows| {
                let mut list = flex_column().gap(4.);
                for (name, size) in rows {
                    let mut row = flex_row()
                        .gap(8.)
                        .height(28.)
                        .child(
                            rest().child(
                                label(
                                    if name.is_empty() {
                                        "No extension".into()
                                    } else {
                                        name.to_string_lossy()
                                    },
                                    14.,
                                )
                                .truncate(true),
                            ),
                        )
                        .child(label(bytes(*size), 14.));
                    if folders {
                        let path = self.root.get_untracked().join(name);
                        row = row.child(
                            button(ButtonVariant::Ghost, ButtonSize::Sm)
                                .aria_label(Some(access::REVEAL_LABEL.into()))
                                .child(icon(Icon::FolderSearch).size(14.))
                                .on_click(move |_| access::reveal(&path)),
                        );
                    }
                    list = list.child(row);
                }
                list
            },
        );
        flex_column()
            .min_height(0.)
            .gap(6.)
            .child(live(move || self.status.get(), 13.).truncate(true))
            .child(
                rest()
                    .min_height(0.)
                    .child(scroll_area().height(pct(100.)).child(rows)),
            )
            .height(pct(100.))
            .into_element()
    }

    fn start_load(self, root: PathBuf) {
        self.choosing.set(false);
        self.folder_input.set(root.display().to_string());
        let token = self.generation.get_untracked();
        let run = token.fetch_add(1, Ordering::Relaxed) + 1;
        self.indexing.set(true);
        self.discovered.set(Vec::new());
        self.verify_after_scan.set(false);
        self.totals.set(PartialTotals::default());
        self.root.set(root.clone());
        self.tree.set(None);
        self.inventory.update(|i| *i = None);
        self.copies.set(None);
        self.verifying.set(false);
        self.volume.set(None);
        self.branch.set(vec![]);
        self.limit.set(50);
        self.status.set(format!("Scanning {}", root.display()));
        self.revision.update(|r| *r += 1);
        let current = token.clone();
        let inbox = gui::mailbox(move |(volume, path): (Option<(u64, u64)>, String)| {
            if current.load(Ordering::Relaxed) == run && self.indexing.get_untracked() {
                self.volume.set(volume);
                self.status.set(path);
            }
        });
        let generation = token.clone();
        let discovered = gui::mailbox(move |mut batch: Vec<Arc<inventory::Record>>| {
            if generation.load(Ordering::Relaxed) == run && self.indexing.get_untracked() {
                self.root.with_untracked(|root| {
                    self.totals.update(|totals| {
                        for r in &batch {
                            let ext = r.path.extension().unwrap_or_default().to_ascii_lowercase();
                            *totals.types.entry(ext).or_default() += r.bytes;
                            if let Ok(relative) = r.path.strip_prefix(root) {
                                let mut parts = relative.iter();
                                if let (Some(dir), Some(_)) = (parts.next(), parts.next()) {
                                    *totals.folders.entry(dir.to_owned()).or_default() += r.bytes;
                                }
                            }
                        }
                    })
                });
                self.discovered.update(|records| records.append(&mut batch));
            }
        });
        let worker = token.clone();
        gui::spawn(
            move |cancel| {
                let volume = scan::volume(&root);
                let mut last = Instant::now();
                inbox
                    .send((volume, format!("Scanning {}", root.display())))
                    .ok();
                let home = home();
                let mut batch = Vec::new();
                let mut sent_at = None::<Instant>;
                inventory::scan_observing(
                    &root,
                    &home,
                    access::granted(&home),
                    &|| cancel.is_cancelled() || worker.load(Ordering::Relaxed) != run,
                    &mut |p, measured| {
                        if last.elapsed() >= Duration::from_millis(200) {
                            inbox
                                .send((
                                    volume,
                                    format!("{} measured · {}", bytes(measured), p.display()),
                                ))
                                .ok();
                            last = Instant::now();
                        }
                    },
                    &mut |record| {
                        batch.push(record.clone());
                        if sent_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
                            discovered.send(std::mem::take(&mut batch)).ok();
                            sent_at = Some(Instant::now());
                        }
                    },
                )
            },
            move |result| {
                if token.load(Ordering::Relaxed) != run {
                    return;
                }
                self.indexing.set(false);
                self.discovered.set(Vec::new());
                self.totals.set(PartialTotals::default());
                match result {
                    Ok((tree, index)) => {
                        self.inventory.update(|v| *v = Some(Arc::new(index)));
                        self.tree.set(Some(Arc::new(tree)));
                        self.status.set(String::new());
                        if self.verify_after_scan.get_untracked() {
                            self.verify();
                        }
                    }
                    Err(e) => self.status.set(format!("Could not scan folder · {e}")),
                }
                self.revision.update(|r| *r += 1);
            },
        );
    }
}

fn action(name: &str, click: impl Fn() + 'static) -> Element {
    button(ButtonVariant::Outline, ButtonSize::Sm)
        .child(text(name.to_owned()))
        .on_click(move |_| click())
        .into_element()
}

fn volume_root(path: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        let data = Path::new("/System/Volumes/Data");
        if let (Ok(a), Ok(b)) = (path.metadata(), data.metadata())
            && crate::platform::device(&a) == crate::platform::device(&b)
        {
            return data.to_owned();
        }
    }
    let device = path.metadata().ok().map(|m| crate::platform::device(&m));
    path.ancestors()
        .take_while(|p| p.metadata().ok().map(|m| crate::platform::device(&m)) == device)
        .last()
        .unwrap_or(path)
        .to_owned()
}

pub(super) fn page(state: State) -> Element {
    let e = state.explorer;
    flex_column()
        .height(pct(100.0))
        .gap(10.0)
        .child(
            flex_row()
                .gap(6.0)
                .child(rest().child(label("Explore storage", 26.0).font_weight(700)))
                .child(action("Location", move || e.choosing.update(|v| *v = !*v)))
                .child(
                    button(ButtonVariant::Ghost, ButtonSize::Sm)
                        .icon_start(icon(Icon::RefreshCw).size(15.0))
                        .aria_label(Some("Refresh storage map".into()))
                        .on_click(move |_| e.load(e.root.get_untracked())),
                ),
        )
        .child(show(
            move || e.choosing.get(),
            move || {
                flex_column()
                    .padding(10.0)
                    .gap(6.0)
                    .radius(8.0)
                    .background(hex(CARD))
                    .child(
                        flex_row()
                            .gap(6.0)
                            .child(action("Workspace", move || {
                                e.load(state.dirs.get_untracked().1)
                            }))
                            .child(action("Whole volume", move || {
                                e.load(volume_root(&state.dirs.get_untracked().1))
                            })),
                    )
                    .child(
                        flex_row()
                            .gap(6.0)
                            .child(
                                rest().child(
                                    shadcn::input()
                                        .placeholder("Folder path")
                                        .model(e.folder_input),
                                ),
                            )
                            .child(action("Scan folder", move || {
                                let value = e.folder_input.get_untracked();
                                e.load(state.dirs.get_untracked().1.join(value));
                            })),
                    )
            },
        ))
        .child(
            flex_row()
                .padding(12.0)
                .gap(12.0)
                .radius(9.0)
                .border(1.0)
                .border_color(hex(LINE))
                .background(hex(CARD))
                .child(icon(Icon::Layers).size(24.0).text_color(hex(MUTED)))
                .child(
                    rest()
                        .child(label("Storage volume", 15.0).font_weight(650))
                        .child(
                            live(
                                move || {
                                    e.volume.get().map_or_else(
                                        || "Measuring…".into(),
                                        |(all, _)| format!("{} total", bytes(all)),
                                    )
                                },
                                12.0,
                            )
                            .text_color(hex(MUTED)),
                        ),
                )
                .child(
                    rest()
                        .gap(5.0)
                        .child(live(
                            move || {
                                e.volume.get().map_or_else(String::new, |(all, free)| {
                                    format!(
                                        "{} used · {} free",
                                        bytes(all.saturating_sub(free)),
                                        bytes(free)
                                    )
                                })
                            },
                            12.0,
                        ))
                        .child(
                            div()
                                .height(7.0)
                                .radius(4.0)
                                .overflow(Overflow::Hidden)
                                .background(hex(LINE))
                                .child(div().height(7.0).background(hex(ACCENT)).width(
                                    move || {
                                        Length::Fraction(e.volume.get().map_or(
                                            0.0,
                                            |(all, free)| {
                                                all.saturating_sub(free) as f32 / all.max(1) as f32
                                            },
                                        ))
                                    },
                                )),
                        ),
                ),
        )
        .child(dynamic_view(
            move || {
                (
                    e.revision.get(),
                    e.branch.get(),
                    e.limit.get(),
                    gui::environment::window_size().is_some_and(|(w, _)| w >= 1040.0),
                )
            },
            move |(_, branch, limit, wide)| {
                let Some(tree) = e.tree.get_untracked() else {
                    return rest()
                        .min_height(0.)
                        .child(e.live_breakdown(true))
                        .into_element();
                };
                let mut node = tree.as_ref();
                let mut path = e.root.get_untracked();
                for &index in branch {
                    let Some(next) = node.children.get(index) else {
                        break;
                    };
                    node = next;
                    path.push(&node.name);
                }
                let enter = move |i| {
                    e.limit.set(50);
                    e.branch.update(|b| b.push(i));
                };
                let mut panel = rest().min_height(0.0).gap(8.0);
                let mut location = flex_row()
                    .gap(8.0)
                    .child(icon(Icon::Folder).size(16.0).text_color(hex(MUTED)));
                if !branch.is_empty() {
                    location = location.child(action("Up", move || {
                        e.limit.set(50);
                        e.branch.update(|b| {
                            b.pop();
                        });
                    }));
                }
                panel = panel.child(
                    location
                        .child(
                            rest().child(
                                label(
                                    path.file_name()
                                        .unwrap_or(path.as_os_str())
                                        .to_string_lossy(),
                                    16.0,
                                )
                                .font_weight(600)
                                .truncate(true),
                            ),
                        )
                        .child(label(bytes(node.bytes), 16.0)),
                );
                let selected_path = path.clone();
                let path_for_review = path.clone();
                panel = panel.child(show(
                    move || {
                        state
                            .items
                            .with(|items| items.iter().any(|i| i.path == selected_path))
                    },
                    move || {
                        let target = path_for_review.clone();
                        action("Review cleanup item", move || {
                            if let Some(group) = state.items.with_untracked(|items| {
                                items.iter().find(|i| i.path == target).map(|i| i.group)
                            }) {
                                state.filter.set(None);
                                state.group.set(Some(group));
                                e.active.set(false);
                            }
                        })
                    },
                ));
                let unit = if node.children.len() == 1 {
                    "entry"
                } else {
                    "entries"
                };
                let details = if node.skipped > 0 {
                    format!(
                        "{} {unit} · {} unreadable",
                        node.children.len(),
                        node.skipped
                    )
                } else {
                    format!("{} {unit}", node.children.len())
                };

                let tiles: Vec<_> = node
                    .children
                    .iter()
                    .take(7)
                    .enumerate()
                    .take_while(|(_, c)| c.bytes > 0)
                    .map(|(i, c)| {
                        (
                            c.bytes,
                            c.name.to_string_lossy().into_owned(),
                            Some((i, c.directory, path.join(&c.name))),
                            c.children
                                .iter()
                                .take(12)
                                .map(|child| child.bytes)
                                .collect(),
                        )
                    })
                    .collect();
                let mut body = if *wide {
                    flex_row().align_items(Align::Stretch)
                } else {
                    flex_column()
                };
                body = body
                    .flex_grow(1.0)
                    .flex_basis(0.0)
                    .min_height(0.0)
                    .gap(10.0);
                if !tiles.is_empty() {
                    let mut tiles = tiles;
                    let other = node.children[tiles.len()..]
                        .iter()
                        .fold(0u64, |sum, c| sum.saturating_add(c.bytes));
                    if other > 0 {
                        tiles.push((other, "Other entries".into(), None, vec![]));
                    }
                    let frame = if *wide {
                        rest()
                    } else {
                        flex_column().height(pct(48.0))
                    };
                    body = body.child(
                        frame
                            .min_height(0.0)
                            .min_width(0.0)
                            .radius(10.0)
                            .overflow(Overflow::Hidden)
                            .child(map(&tiles, true, e, 1.0)),
                    );
                }
                let mut inspector = if *wide {
                    flex_column().width(300.0)
                } else {
                    rest()
                };
                inspector = inspector
                    .min_height(0.0)
                    .radius(10.0)
                    .border(1.0)
                    .border_color(hex(LINE))
                    .background(hex(CARD))
                    .child(
                        flex_row()
                            .padding(12.0)
                            .child(rest().child(label("Contents", 18.0).font_weight(650)))
                            .child(label(details, 12.0).text_color(hex(MUTED))),
                    );
                let mut rows = flex_column();
                for (i, child) in node.children.iter().take(*limit).enumerate() {
                    let target = path.join(&child.name);
                    let reveal = target.clone();
                    let dir = child.directory;
                    let share = 100.0 * child.bytes as f64 / node.bytes.max(1) as f64;
                    let color = if i < 7 { INKS[i].1 } else { MUTED };
                    rows = rows.child(
                        flex_row()
                            .height(49.0)
                            .padding_left(12.0)
                            .padding_right(6.0)
                            .gap(8.0)
                            .border_top(1.0)
                            .border_color(hex(LINE))
                            .child(
                                div()
                                    .width(8.0)
                                    .height(8.0)
                                    .radius(3.0)
                                    .background(hex(color)),
                            )
                            .child(
                                rest()
                                    .gap(4.0)
                                    .focusable()
                                    .role(gui::Role::Button)
                                    .on_click(move |_| {
                                        if dir {
                                            enter(i)
                                        } else {
                                            access::reveal(&target)
                                        }
                                    })
                                    .child(
                                        flex_row()
                                            .gap(6.0)
                                            .child(
                                                rest().child(
                                                    label(child.name.to_string_lossy(), 13.0)
                                                        .font_weight(600)
                                                        .truncate(true),
                                                ),
                                            )
                                            .child(label(bytes(child.bytes), 13.0)),
                                    )
                                    .child(
                                        flex_row()
                                            .gap(8.0)
                                            .child(
                                                label(format!("{share:.1}%"), 11.0)
                                                    .text_color(hex(MUTED)),
                                            )
                                            .child(
                                                rest().height(3.0).background(hex(LINE)).child(
                                                    div()
                                                        .height(3.0)
                                                        .width(pct(share as f32))
                                                        .background(hex(color)),
                                                ),
                                            ),
                                    ),
                            )
                            .child(
                                button(ButtonVariant::Ghost, ButtonSize::Sm)
                                    .icon_start(icon(Icon::FolderSearch).size(13.0))
                                    .aria_label(Some(access::REVEAL_LABEL.into()))
                                    .on_click(move |_| access::reveal(&reveal)),
                            ),
                    );
                }
                if node.children.len() > *limit {
                    rows = rows.child(action("Show more", move || e.limit.update(|n| *n += 50)));
                }
                inspector = inspector.child(
                    div()
                        .flex_grow(1.0)
                        .min_height(0.0)
                        .child(scroll_area().height(pct(100.0)).child(rows)),
                );
                panel.child(body.child(inspector)).into_element()
            },
        ))
        .into_element()
}

type Tile = (u64, String, Option<(usize, bool, PathBuf)>, Vec<u64>);
const INKS: [(u32, u32); 7] = [
    (0x482197, 0x9957fb),
    (0x104478, 0x159ed6),
    (0x721a67, 0xe656b4),
    (0x803c3e, 0xfa927b),
    (0x233d89, 0x6789fa),
    (0x524082, 0xb39ae7),
    (0x175b67, 0x5ac9bc),
];

fn map(tiles: &[Tile], horizontal: bool, e: Explorer, area: f64) -> Element {
    if let [(size, name, target, children)] = tiles {
        use gui::style::{Calc, LinearGradient, Stop, StopColor};
        let (base, highlight) = target
            .as_ref()
            .map_or((0x41334d, 0x78668a), |t| INKS[t.0 % INKS.len()]);
        let gradient = LinearGradient::new(
            135.0,
            [
                Stop {
                    at: Calc::fraction(0.0),
                    color: StopColor::Color(hex(base)),
                },
                Stop {
                    at: Calc::fraction(1.0),
                    color: StopColor::Color(hex(highlight)),
                },
            ]
            .into(),
        );
        let mut cell = flex_column()
            .width(pct(100.0))
            .height(pct(100.0))
            .min_width(0.0)
            .min_height(0.0)
            .overflow(Overflow::Hidden)
            .background(hex(base))
            .background_image(gradient)
            .radius(5.0)
            .border(1.0)
            .border_color(hex(BACKGROUND))
            .padding(8.0)
            .justify_content(Justify::Center)
            .text_color(hex(0xffffff))
            .child(
                label(name.clone(), if area >= 0.25 { 20.0 } else { 13.0 })
                    .font_weight(600)
                    .truncate(true),
            );
        if area >= 0.10 {
            cell = cell.child(
                label(bytes(*size), if area >= 0.25 { 32.0 } else { 18.0 })
                    .font_weight(700)
                    .truncate(true),
            );
        }
        if area >= 0.18 {
            cell = cell.child(label(format!("{:.1}%", area * 100.0), 12.0));
            if children.len() > 1 {
                let mut breakdown = flex_row()
                    .height(5.0)
                    .width(pct(78.0))
                    .background(hex(base));
                for child in children {
                    breakdown = breakdown.child(
                        div()
                            .height(5.0)
                            .width(pct(100.0 * *child as f32 / (*size).max(1) as f32))
                            .background(hex(highlight))
                            .border_right(1.0)
                            .border_color(hex(base)),
                    );
                }
                cell = cell.child(breakdown);
            }
        }
        if let Some((i, dir, path)) = target.clone() {
            cell = cell.role(gui::Role::Button).focusable().on_click(move |_| {
                if dir {
                    e.limit.set(50);
                    e.branch.update(|b| b.push(i));
                } else {
                    access::reveal(&path);
                }
            });
        }
        return cell.into_element();
    }
    let total = tiles.iter().map(|t| t.0 as f64).sum::<f64>();
    let mut left = tiles[0].0 as f64;
    let mut split = 1;
    while split + 1 < tiles.len() && left + tiles[split].0 as f64 / 2.0 < total / 2.0 {
        left += tiles[split].0 as f64;
        split += 1;
    }
    let mut box_ = if horizontal {
        flex_row()
    } else {
        flex_column()
    };
    for (part, ratio) in [
        (&tiles[..split], left / total),
        (&tiles[split..], 1.0 - left / total),
    ] {
        let cell = div().min_width(0.0).min_height(0.0);
        let cell = if horizontal {
            cell.width(pct((ratio * 100.0) as f32)).height(pct(100.0))
        } else {
            cell.height(pct((ratio * 100.0) as f32)).width(pct(100.0))
        };
        box_ = box_.child(cell.child(map(part, !horizontal, e, area * ratio)));
    }
    box_.width(pct(100.0)).height(pct(100.0)).into_element()
}
