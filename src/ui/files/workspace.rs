use super::*;
use inventory::Inventory;
use std::{collections::BTreeMap, sync::Arc};

pub(super) const PURPLE: u32 = 0x9365ee;
pub(super) const BLUE: u32 = 0x3caaed;
pub(super) const GOLD: u32 = 0xeeb84e;
pub(super) const PINK: u32 = 0xe773b3;
pub(super) const GREEN: u32 = 0x8adb95;
pub(super) type Copies = BTreeMap<PathBuf, PathBuf>;

pub(super) fn card() -> gui::Div {
    flex_column()
        .min_width(0.)
        .min_height(0.)
        .radius(15.)
        .border(1.)
        .border_color(hex(0x394056))
        .background(hex(CARD))
        .background_image(appearance::panel())
        .overflow(Overflow::Hidden)
}
pub(super) fn weight(node: gui::Div, w: f32) -> gui::Div {
    node.flex_basis(0.).flex_grow(w).min_width(0.)
}
pub(super) fn title(s: impl Into<String>, size: f32) -> gui::Text {
    label(s, size).font_weight(600).truncate(true)
}
pub(super) fn hint(s: impl Into<String>) -> gui::Text {
    label(s, 14.).text_color(hex(MUTED)).truncate(true)
}
pub(super) fn hrow() -> gui::Div {
    flex_row().align_items(Align::Stretch).gap(14.)
}
pub(super) fn ink(g: Icon, c: u32, size: f32) -> gui::Element {
    icon(g)
        .size(size)
        .stroke_width(1.8)
        .text_color(hex(c))
        .into_element()
}
pub(super) fn clickable(node: gui::Div, f: impl Fn() + 'static) -> gui::Div {
    node.role(gui::Role::Button)
        .focusable()
        .on_click(move |_| f())
}
pub(super) fn chip(s: impl Into<String>, active: bool, f: impl Fn() + 'static) -> gui::Div {
    let n = flex_row()
        .height(33.)
        .padding_left(13.)
        .padding_right(13.)
        .align_items(Align::Center)
        .radius(17.)
        .flex_shrink(0.);
    let n = if active {
        n.background_image(appearance::iris())
    } else {
        n.background(hex(0x282e43))
    };
    clickable(n.child(label(s, 14.).truncate(true)), f)
}
pub(super) fn glyph_box(g: Icon, c: u32, sz: f32) -> gui::Div {
    flex_row()
        .width(sz)
        .height(sz)
        .radius(sz * 0.24)
        .flex_shrink(0.)
        .justify_content(Justify::Center)
        .border(1.)
        .border_color(hex(c).mix_oklab(hex(0x272c41), 0.40))
        .background_image(appearance::wash(
            151.,
            hex(c).mix_oklab(hex(0x373851), 0.37),
            hex(c).mix_oklab(hex(0x171b30), 0.76),
        ))
        .child(
            icon(g)
                .size(sz * 0.60)
                .stroke_width(1.8)
                .text_color(hex(c).mix_oklab(Color::WHITE, 0.75)),
        )
}
pub(super) fn meta(k: impl Into<String>, v: impl Into<String>) -> gui::Div {
    flex_row()
        .gap(8.)
        .height(35.)
        .border_bottom(1.)
        .border_color(hex(0x32384b))
        .child(rest().child(hint(k)))
        .child(rest().flex_grow(1.5).child(label(v, 14.).truncate(true)))
}
pub(super) fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub(super) fn filename(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub(super) fn category(r: &Record) -> &'static str {
    match ext(&r.path).as_str() {
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "bz2" => "Archives",
        "dmg" | "pkg" | "exe" | "msi" | "deb" | "rpm" | "iso" => "Installers",
        _ => inventory::NAMES[r.kind],
    }
}
pub(super) fn pict(cat: &str) -> (Icon, u32) {
    match cat {
        "Videos" => (Icon::Svg(&appearance::MOVIE), 0xc18df7),
        "Photos" => (Icon::Image, 0xf4b44a),
        "Archives" => (Icon::Archive, GOLD),
        "Installers" => (Icon::Download, BLUE),
        "Apps" => (Icon::Svg(&appearance::APPS), BLUE),
        "Documents" => (Icon::FileText, 0x8eaff4),
        "Original" => (Icon::BadgeCheck, GREEN),
        _ => (Icon::File, 0xbab0e2),
    }
}
pub(super) fn age_days(r: &Record) -> u64 {
    r.modified
        .and_then(|d| d.elapsed().ok())
        .map_or(0, |d| d.as_secs() / 86400)
}
pub(super) fn age(r: &Record) -> String {
    let days = age_days(r);
    if r.modified.is_none() {
        "Unknown".into()
    } else if days >= 365 {
        format!("{:.1} years", days as f64 / 365.)
    } else if days == 0 {
        "Today".into()
    } else {
        format!("{days} days")
    }
}
pub(super) fn bar(parts: &[(u64, u32)], h: f32) -> gui::Div {
    let total = parts.iter().map(|p| p.0 as f64).sum::<f64>().max(1.);
    flex_row()
        .height(h)
        .flex_shrink(0.)
        .radius(h / 2.)
        .overflow(Overflow::Hidden)
        .background(hex(LINE))
        .children(parts.iter().filter(|p| p.0 != 0).map(|&(v, c)| {
            div()
                .height(h)
                .width(Length::Fraction((v as f64 / total) as f32))
                .background_image(if c == PURPLE {
                    appearance::gradient(100., [(0., 0xe29aee), (0.58, 0xac79ed), (1., 0x8070eb)])
                } else {
                    appearance::wash(104., hex(c).mix_oklab(Color::WHITE, 0.10), hex(c))
                })
        }))
}
pub(super) fn stat(
    g: Icon,
    c: u32,
    k: &str,
    v: impl Into<String>,
    note: impl Into<String>,
) -> gui::Div {
    weight(card(), 1.)
        .justify_content(Justify::Center)
        .padding(16.)
        .child(
            flex_row()
                .gap(14.)
                .child(glyph_box(g, c, 48.))
                .child(rest().child(hint(k)).child(title(v, 23.)).child(hint(note))),
        )
}
pub(super) fn strip(
    g: Icon,
    c: u32,
    name: &str,
    note: String,
    total: u64,
    capacity: u64,
    detail: String,
) -> gui::Div {
    flex_row()
        .gap(18.)
        .height(63.)
        .padding_left(13.)
        .padding_right(13.)
        .child(if name == "Local Disk" {
            dashboard::drive_icon(56., false)
        } else {
            glyph_box(g, c, 48.).into_element()
        })
        .child(
            rest()
                .flex_grow(0.46)
                .child(title(name, 19.))
                .child(hint(note)),
        )
        .child(
            rest()
                .gap(5.)
                .child(
                    flex_row()
                        .child(rest().child(title(format!("{} used", bytes(total)), 15.)))
                        .child(hint(detail)),
                )
                .child(bar(
                    &[(total, PURPLE), (capacity.saturating_sub(total), 0x444c69)],
                    16.,
                )),
        )
}
#[derive(Clone, Copy)]
pub(super) struct Controls {
    pub q: Signal<String>,
    pub filter: Signal<String>,
    pub sort: Signal<usize>,
    pub focus: Signal<Option<usize>>,
    pub inspected: Signal<Option<PathBuf>>,
    pub limit: Signal<usize>,
    pub oldest: Signal<bool>,
    pub big: Signal<bool>,
    pub location: Signal<String>,
}
impl Controls {
    pub fn set_filter(self, f: String) {
        self.filter.set(f);
        self.limit.set(50);
        self.focus.set(None);
    }
}
pub(super) fn menu(
    options: Vec<String>,
    current: impl Fn() -> String + 'static,
    choose: impl Fn(String) + 'static,
    width: f32,
) -> Element {
    let value = gui::Bind::value(move || Some(current())).on_change(move |s: Option<String>| {
        if let Some(s) = s {
            choose(s)
        }
    });
    shadcn::select(value, move |cx| {
        let options = options.clone();
        vec![
            cx.value("Choose…"),
            cx.content(move |menu| {
                options
                    .iter()
                    .map(|s| menu.item(s.clone(), s.clone()).finish())
                    .collect()
            })
            .finish(),
        ]
    })
    .width(width)
    .height(32.)
    .background(hex(0x282e43))
    .into_element()
}
pub(super) fn search(c: Controls, page: Page) -> gui::Div {
    flex_row()
        .gap(6.)
        .min_width(85.)
        .padding_left(10.)
        .radius(16.)
        .border(1.)
        .border_color(hex(LINE))
        .background(hex(0x1a2033))
        .child(ink(Icon::Search, MUTED, 16.))
        .child(
            rest().child(
                shadcn::input()
                    .placeholder(format!("Search {}…", page.title().to_lowercase()))
                    .model(c.q)
                    .height(32.)
                    .border(0.)
                    .background(Color::TRANSPARENT),
            ),
        )
}
pub(super) fn desc(p: Page) -> &'static str {
    match p {
        Page::Large => "Find, compare, and review files over 1 GB to free up significant space.",
        Page::Media => {
            "Browse your photos and video clips, see which ones take up the most space, and select items to review."
        }
        Page::Apps => {
            "See which apps take up the most space, inspect their files, and review unused app data."
        }
        Page::Downloads => {
            "Manage your downloaded files, find installers and archives, and review large downloads you may not need."
        }
        Page::Duplicates => {
            "Find and remove identical files to reclaim space, keeping one protected original for each set."
        }
        Page::Old => {
            "Find and review files last modified over one year ago, so you can safely free up space."
        }
        Page::Settings => {
            "Choose what to scan, run a scan, explore your disk, and manage cleanup categories."
        }
        Page::Kind(_) => "Inspect files in this category and review your selection.",
    }
}
pub(super) struct Model {
    pub index: Arc<Inventory>,
    pub copies: Option<Arc<Copies>>,
    pub ids: Vec<usize>,
    pub total: u64,
    pub cats: BTreeMap<&'static str, (usize, u64)>,
    pub groups: Vec<(PathBuf, Vec<usize>)>,
    pub group_for_keeper: BTreeMap<PathBuf, usize>,
}
impl Model {
    fn new(index: Arc<Inventory>, copies: Option<Arc<Copies>>, p: Page) -> Self {
        let mut ids = Vec::new();
        let mut total = 0u64;
        let mut cats = BTreeMap::new();
        let mut grouped = BTreeMap::<PathBuf, Vec<usize>>::new();
        for (i, r) in index.files.iter().enumerate() {
            if !p.matches(r, &index.root) {
                continue;
            }
            if p == Page::Duplicates {
                let Some(keep) = copies.as_deref().and_then(|c| c.get(&r.path)) else {
                    continue;
                };
                grouped.entry(keep.clone()).or_default().push(i);
            } else if p == Page::Apps {
                let app = r
                    .path
                    .ancestors()
                    .find(|a| a.extension().is_some_and(|t| t.eq_ignore_ascii_case("app")))
                    .unwrap_or(&r.path);
                grouped.entry(app.to_owned()).or_default().push(i);
            }
            ids.push(i);
            total = total.saturating_add(r.bytes);
            let cat = cats.entry(category(r)).or_insert((0, 0u64));
            cat.0 += 1;
            cat.1 = cat.1.saturating_add(r.bytes);
        }
        let mut groups: Vec<_> = grouped.into_iter().collect();
        groups.sort_by_cached_key(|(_, v)| {
            std::cmp::Reverse(v.iter().map(|&i| index.files[i].bytes).sum::<u64>())
        });
        let group_for_keeper = groups
            .iter()
            .enumerate()
            .map(|(i, (p, _))| (p.clone(), i))
            .collect();
        Self {
            index,
            copies,
            ids,
            total,
            cats,
            groups,
            group_for_keeper,
        }
    }
    pub fn cat(&self, s: &str) -> (usize, u64) {
        self.cats.get(s).copied().unwrap_or_default()
    }
}
pub(super) fn screen(state: State, page: Page) -> Element {
    let c = Controls {
        q: Signal::new(String::new()),
        filter: Signal::new(String::new()),
        sort: Signal::new(if page == Page::Old { 2 } else { 0 }),
        focus: Signal::new(None),
        inspected: Signal::new(None),
        limit: Signal::new(50),
        oldest: Signal::new(false),
        big: Signal::new(false),
        location: Signal::new(String::new()),
    };
    let width = move || gui::environment::window_size().map_or(900, |(w, _)| w as i32);
    let head = flex_column()
        .padding_left(12.)
        .child(title(page.title(), 34.))
        .child(label(desc(page), 17.).text_color(hex(0xd2d7e8)));
    let e = state.explorer;
    let content = dynamic_view(
        move || {
            (
                e.inventory.with(|x| x.as_ref().map(Arc::as_ptr)),
                e.copies.with(|x| x.as_ref().map(Arc::as_ptr)),
            )
        },
        move |_| {
            if page == Page::Settings {
                return dynamic_view(dashboard::wide, move |_| preferences::settings(state))
                    .into_element();
            }
            let Some(index) = e.inventory.get_untracked() else {
                return card()
                    .padding(24.)
                    .child(live(move || e.status.get(), 16.))
                    .into_element();
            };
            if page == Page::Duplicates && e.copies.with_untracked(Option::is_none) {
                return card()
                    .padding(24.)
                    .gap(12.)
                    .child(title("Compare file contents", 22.))
                    .child(hint("One original stays protected in each set."))
                    .child(
                        button(ButtonVariant::Outline, ButtonSize::Sm)
                            .disabled(move || e.verifying.get())
                            .child(live(
                                move || {
                                    if e.verifying.get() {
                                        "Comparing files…".into()
                                    } else {
                                        "Find duplicates".into()
                                    }
                                },
                                15.,
                            ))
                            .on_click(move |_| e.verify()),
                    )
                    .into_element();
            }
            let m = Arc::new(Model::new(index, e.copies.get_untracked(), page));
            dynamic_view(
                move || width() / 16,
                move |_| listings::layout(state, page, m.clone(), c, width()),
            )
            .into_element()
        },
    );
    let mut body = flex_column()
        .height(pct(100.))
        .min_height(0.)
        .gap(12.)
        .child(head)
        .child(rest().min_height(0.).child(content));
    if page != Page::Settings {
        body = body.child(dashboard::footer(state, Some(c.inspected)))
    }
    body.into_element()
}
