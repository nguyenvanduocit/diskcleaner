use super::*;
mod listings;
mod preferences;
mod preview;
mod workspace;
use crate::{
    Removal,
    inventory::{self, Record},
};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Large,
    Media,
    Apps,
    Downloads,
    Duplicates,
    Old,
    Settings,
    Kind(usize),
}
pub(super) const NAV: [Page; 7] = [
    Page::Large,
    Page::Media,
    Page::Apps,
    Page::Downloads,
    Page::Duplicates,
    Page::Old,
    Page::Settings,
];
impl Page {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Large => "Large Files",
            Self::Media => "Photos & Videos",
            Self::Apps => "Apps",
            Self::Downloads => "Downloads",
            Self::Duplicates => "Duplicates",
            Self::Old => "Old Files",
            Self::Settings => "Settings",
            Self::Kind(k) => inventory::NAMES[k],
        }
    }
    pub(super) fn glyph(self) -> Icon {
        match self {
            Self::Large => Icon::Layers,
            Self::Media => Icon::Image,
            Self::Apps => Icon::Svg(&appearance::APPS),
            Self::Downloads => Icon::Download,
            Self::Duplicates => Icon::Copy,
            Self::Old => Icon::Clock,
            Self::Settings => Icon::Settings,
            Self::Kind(_) => Icon::Folder,
        }
    }
    fn matches(self, r: &Record, root: &Path) -> bool {
        match self {
            Self::Large => r.len > 1_000_000_000,
            Self::Media => matches!(r.kind, 0 | 4),
            Self::Apps => r.kind == 1,
            Self::Downloads => {
                r.path
                    .strip_prefix(root)
                    .unwrap_or(&r.path)
                    .components()
                    .any(|p| p.as_os_str().eq_ignore_ascii_case("Downloads"))
                    || root
                        .file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("Downloads"))
            }
            Self::Old => inventory::old(r),
            Self::Kind(k) => r.kind == k,
            Self::Duplicates => true,
            Self::Settings => false,
        }
    }
    pub(super) fn open(self, state: State) {
        state.explorer.leave();
        state.group.set(None);
        state.browse.set(Some(self));
        if state.explorer.root.get_untracked().as_os_str().is_empty() {
            state.explorer.load(state.dirs.get_untracked().1);
        }
        if self == Self::Duplicates {
            state.explorer.verify();
        }
    }
}
pub(super) fn nav(state: State, p: Page) -> Element {
    appearance::nav(move || !state.explorer.active.get() && state.browse.get() == Some(p))
        .height(move || if dashboard::wide() { 50.0 } else { 34.0 })
        .gap(12.)
        .padding_left(11.)
        .radius(9.)
        .role(gui::Role::Button)
        .focusable()
        .on_click(move |_| p.open(state))
        .child(
            icon(p.glyph())
                .size(22.0)
                .stroke_width(1.8)
                .text_color(hex(0xe5e5f8)),
        )
        .child(
            label(p.title(), 15.0).text_size(move || if dashboard::wide() { 17.0 } else { 14.0 }),
        )
        .into_element()
}
fn back(state: State) {
    state.browse.set(None);
    state.group.set(None);
    state.explorer.leave();
}
fn reviewed(r: &Record, keep: Option<PathBuf>) -> Option<Item> {
    Some(Item {
        id: r.path.display().to_string(),
        path: r.path.clone(),
        name: r.path.file_name()?.to_string_lossy().into_owned(),
        group: "Reviewed files",
        risk: Risk::Review,
        size: r.bytes,
        removal: Removal::ReviewedFile {
            len: r.len,
            modified: r.modified?,
            keep,
        },
    })
}
fn select(state: State, r: &Record, keep: Option<PathBuf>, on: bool) {
    let Some(item) = reviewed(r, keep) else {
        return;
    };
    if on && clean::refusal(&r.path, &state.dirs.get_untracked().0).is_some() {
        return;
    }
    apply(state, vec![item], on);
}
fn apply(state: State, list: Vec<Item>, on: bool) {
    let mut selected = state.selected.get_untracked();
    state.items.update(|items| {
        let mut positions: HashMap<_, _> = items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.id.clone(), i))
            .collect();
        for item in list {
            if on {
                selected.insert(item.id.clone());
                match positions.get(&item.id) {
                    Some(&i)
                        if matches!(item.removal, Removal::ReviewedFile { keep: Some(_), .. }) =>
                    {
                        items[i].removal = item.removal
                    }
                    Some(_) => {}
                    None => {
                        positions.insert(item.id.clone(), items.len());
                        items.push(item);
                    }
                }
            } else {
                selected.remove(&item.id);
            }
        }
        items.sort_by_key(|i| std::cmp::Reverse(i.size));
    });
    state.selected.set(selected);
}
pub(super) fn batch(
    state: State,
    index: &inventory::Inventory,
    records: &[usize],
    copies: Option<&std::collections::BTreeMap<PathBuf, PathBuf>>,
    on: bool,
) {
    let home = state.dirs.get_untracked().0;
    let list = records
        .iter()
        .map(|i| &index.files[*i])
        .filter(|r| r.path.starts_with(&home))
        .filter_map(|r| reviewed(r, copies.and_then(|c| c.get(&r.path)).cloned()))
        .collect();
    apply(state, list, on);
}

pub(super) fn page(state: State) -> Element {
    dynamic_view(
        move || state.browse.get(),
        move |page| {
            let Some(page) = *page else {
                return div().into_element();
            };
            workspace::screen(state, page)
        },
    )
    .into_element()
}
