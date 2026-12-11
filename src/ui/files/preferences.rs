use super::workspace::{card, chip};
use super::{workspace::*, *};

fn section(g: Icon, c: u32, name: &str, subtitle: &str) -> gui::Div {
    flex_row()
        .gap(13.)
        .child(ink(g, c, 37.))
        .child(rest().child(title(name, 22.)).child(hint(subtitle)))
}
fn action(
    g: Icon,
    name: &'static str,
    note: &'static str,
    primary: bool,
    f: impl Fn() + 'static,
) -> gui::Div {
    clickable(
        weight(card(), 1.)
            .justify_content(Justify::Center)
            .align_items(Align::Center)
            .gap(10.)
            .padding(8.)
            .background_image(if primary {
                appearance::iris()
            } else {
                dashboard::surface(0x30364e, 0x202638)
            })
            .child(ink(g, if primary { 0xf0ddff } else { ACCENT }, 37.))
            .child(title(name, 17.))
            .child(label(note, 14.).text_align(TextAlign::Center)),
        f,
    )
}
pub(super) fn settings(state: State) -> Element {
    let initial = state.dirs.get_untracked().1;
    let input = Signal::new(initial.display().to_string());
    let wide = dashboard::wide();
    let scan = move || {
        let path = PathBuf::from(input.get_untracked());
        if path.is_absolute() && path.is_dir() {
            if state.phase.get_untracked() == Phase::Idle {
                state.dirs.update(|p| p.1 = path);
                state.scan();
                back(state)
            }
        } else {
            state
                .message
                .set("Choose an existing absolute folder path.".into())
        }
    };
    let split = || if wide { hrow() } else { flex_column().gap(12.) };
    let target=weight(card(),1.).padding(19.).gap(15.).child(section(Icon::Folder,PURPLE,"Scan Target","Choose the folder or disk you want to analyze."))
        .child(flex_row().gap(9.).child(rest().child(shadcn::input().model(input).height(43.).background(hex(0x22283c))))
        .child(chip("Browse…",false,move||{
            #[cfg(target_os="macos")]
            gui::spawn(move|_|std::process::Command::new("/usr/bin/osascript").args(["-e","POSIX path of (choose folder with prompt \"Choose the scan target\")"]).output().ok().filter(|v|v.status.success()).and_then(|v|String::from_utf8(v.stdout).ok()),move|out|if let Some(path)=out{input.set(path.trim_end().into())});
            #[cfg(not(target_os="macos"))]
            state.explorer.open(state);
        })))
        .child(card().padding(12.).child(flex_row().gap(15.).child(appearance::file_icon("Folders",51.)).child(rest().child(live(move||filename(Path::new(&input.get())),19.).font_weight(650)).child(live(move||input.get(),14.).truncate(true)).child(hint("Storage scan location")))));
    let quick = weight(card(), 1.)
        .padding(18.)
        .gap(13.)
        .child(section(
            Icon::Sparkles,
            GOLD,
            "Quick Actions",
            "Get going with the most common tasks.",
        ))
        .child(weight(
            hrow()
                .child(action(
                    Icon::Svg(&appearance::PLAY),
                    "Start Scan",
                    "Analyze the selected folder",
                    true,
                    scan,
                ))
                .child(action(
                    Icon::Layers,
                    "Explore storage",
                    "Open the disk explorer",
                    false,
                    move || state.explorer.open(state),
                ))
                .child(action(
                    Icon::FolderSearch,
                    "Categories",
                    "Review cleanup categories",
                    false,
                    move || {
                        back(state);
                        state.group.set(Some(catalog::SYSTEM))
                    },
                )),
            1.,
        ));
    let mut cats = card().padding(18.).gap(12.).child(
        flex_row()
            .child(rest().child(section(
                Icon::Sparkles,
                GOLD,
                "Cleanup Categories",
                "Explore what Disk Scout found in the current scan.",
            )))
            .child(chip("Select recommended", false, move || {
                state.tick_safe(true)
            })),
    );
    let choices = [
        (Page::Large, "Files over 1 GB"),
        (Page::Duplicates, "Identical files"),
        (Page::Old, "Unmodified for 1+ year"),
        (Page::Kind(4), "Photos and images"),
        (Page::Kind(0), "Video files"),
        (Page::Apps, "Applications and app data"),
    ];
    for chunk in choices.chunks(if wide { 3 } else { 2 }) {
        let mut row = hrow();
        for &(p, note) in chunk {
            let (g, col) = match p {
                Page::Kind(k) => pict(inventory::NAMES[k]),
                _ => (p.glyph(), PURPLE),
            };
            let e = state.explorer;
            row = row.child(clickable(
                weight(card(), 1.).padding(12.).child(
                    flex_row()
                        .gap(10.)
                        .child(ink(g, col, 27.))
                        .child(rest().child(title(p.title(), 16.)).child(hint(note)))
                        .child(live(
                            move || {
                                e.inventory.with(|idx| {
                                    idx.as_ref().map_or_else(
                                        || "—".into(),
                                        |idx| {
                                            let shown = match p {
                                                Page::Kind(k) => idx.sizes[k],
                                                Page::Apps => idx.sizes[1],
                                                Page::Duplicates => {
                                                    return e.copies.with(|c| {
                                                        c.as_ref().map_or_else(
                                                            || "Scan".into(),
                                                            |c| {
                                                                bytes(
                                                                    idx.files
                                                                        .iter()
                                                                        .filter(|f| {
                                                                            c.contains_key(&f.path)
                                                                        })
                                                                        .map(|f| f.bytes)
                                                                        .sum(),
                                                                )
                                                            },
                                                        )
                                                    });
                                                }
                                                _ => idx
                                                    .files
                                                    .iter()
                                                    .filter(|f| p.matches(f, &idx.root))
                                                    .map(|f| f.bytes)
                                                    .sum(),
                                            };
                                            bytes(shown)
                                        },
                                    )
                                })
                            },
                            14.,
                        ))
                        .child(ink(Icon::ChevronRight, MUTED, 15.)),
                ),
                move || p.open(state),
            ));
        }
        cats = cats.child(row)
    }
    let options = weight(card(), 1.)
        .padding(17.)
        .gap(13.)
        .child(section(
            Icon::Settings,
            ACCENT,
            "Scan Options",
            "Control how Disk Scout analyzes your files.",
        ))
        .child(
            flex_row()
                .gap(10.)
                .child(ink(Icon::Search, MUTED, 19.))
                .child(rest().child(label("Cleanup scan depth", 16.)))
                .child(clickable(
                    flex_row()
                        .padding(8.)
                        .radius(7.)
                        .background(hex(0x333950))
                        .child(live(
                            move || {
                                if state.deep.get() {
                                    "Deep  ⌄".into()
                                } else {
                                    "Standard  ⌄".into()
                                }
                            },
                            15.,
                        )),
                    move || state.deep.update(|v| *v = !*v),
                )),
        )
        .child(meta("Protected folders", "Subject to disk access"))
        .child(meta("Symbolic links", "Skipped"));
    let automation = weight(card(), 1.)
        .padding(17.)
        .gap(13.)
        .child(section(
            Icon::CalendarDays,
            ACCENT,
            "Automation",
            "Schedule scans while Disk Scout is open.",
        ))
        .child(
            flex_row()
                .gap(12.)
                .child(
                    rest()
                        .child(title("Scheduled scan", 16.))
                        .child(hint("Runs when the current selection is empty.")),
                )
                .child(shadcn::switch().model(state.scheduled).class(move |track| {
                    track
                        .aria_label(Some("Scheduled scan".into()))
                        .background_image(move || {
                            if state.scheduled.get() {
                                appearance::iris()
                            } else {
                                dashboard::surface(0x424a65, 0x2a3147)
                            }
                        })
                })),
        )
        .child(clickable(
            flex_row()
                .height(37.)
                .gap(8.)
                .child(rest().child(hint("Frequency")))
                .child(live(
                    move || {
                        if state.weekly.get() {
                            "Weekly  ⌄".into()
                        } else {
                            "Daily  ⌄".into()
                        }
                    },
                    15.,
                )),
            move || state.weekly.update(|b| *b = !*b),
        ))
        .child(meta("Scan target", "Current folder"));
    scroll_area()
        .height(pct(100.))
        .child(
            flex_column()
                .gap(15.)
                .child(
                    split()
                        .min_height(if wide { 264. } else { 360. })
                        .child(target)
                        .child(quick),
                )
                .child(cats)
                .child(split().min_height(258.).child(options).child(automation))
                .child(live(move || state.message.get(), 14.)),
        )
        .into_element()
}
