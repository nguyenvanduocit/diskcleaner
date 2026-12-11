//! The window: state, the scan and clean jobs, and the view.
//!
//! Laid out as Purge (github.com/jithin-sabu/purge-app, MIT): a sidebar of places, and either the overview (the volume
//! as one bar, then a line per group) or one group's items as cards. The frame never moves: the overview's lines are
//! all there from the start, and a group page shows the scan's progress until it ends.
//!
//! When a scan ends and Claude Code is on the machine, [`claude`] reviews what was found: its notes show on the cards,
//! its summary on the overview, and the places it suggests on a page of their own.

mod appearance;
mod explorer;
mod dashboard;
mod files;

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use gui::component::{dynamic_view, each, show};
use gui::prelude::*;
use gui::{Color, Element, Icon, Signal, div, icon, text, text_bound};
use shadcn::checkbox::CheckedState;
use shadcn::{ButtonSize, ButtonVariant, alert_dialog, progress, scroll_area, spinner};

use appearance::button;
use crate::catalog::{self, GROUPS};
use crate::format::bytes;
use crate::claude::{self, Note, Verdict};
use crate::{Item, Risk, access, clean, scan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Scanning,
    Cleaning,
}

/// What the job threads tell the window.
enum Msg {
    Reading(String),
    Found(Item),
    Cleaned { count: usize, freed: u64 },
    Step(usize, usize),
    Disk(u64, u64),
}

/// What became of one item a cleaning was asked to remove.
struct Outcome {
    id: String,
    report: clean::Report,
    /// Bytes still there.
    left: u64,
}

/// What the window shows and changes.
#[derive(Clone, Copy)]
pub struct State {
    deep: Signal<bool>,
    scheduled: Signal<bool>,
    weekly: Signal<bool>,
    explorer: explorer::Explorer,
    browse: Signal<Option<files::Page>>,
    scan_request:Signal<Option<gui::Sender<()>>>,
    pub items: Signal<Vec<Item>>,
    pub selected: Signal<BTreeSet<String>>,
    pub phase: Signal<Phase>,
    /// The result of the last job, or empty.
    pub message: Signal<String>,
    /// What the running job is on.
    pub reading: Signal<String>,
    /// Space recovered by completed items in the current cleanup.
    pub freed: Signal<u64>,
    /// Completed steps and total steps for the active job.
    pub steps: Signal<(usize, usize)>,
    /// The volume holding home: bytes in all, and free. Zeroes until known.
    pub disk: Signal<(u64, u64)>,
    /// The home folder removal is held to, and the root searched for project artifacts.
    pub dirs: Signal<(PathBuf, PathBuf)>,
    /// The group page shown; `None` shows the overview.
    pub group: Signal<Option<&'static str>>,
    /// The risk a group page is narrowed to.
    pub filter: Signal<Option<Risk>>,
    pub full_access: Signal<bool>,
    /// Where Claude Code stands, and its review of the last scan.
    pub claude: Signal<claude::Status>,
    /// Claude's word on items, by id.
    pub notes: Signal<HashMap<String, Note>>,
    /// Claude's summary of the last scan, or empty.
    pub summary: Signal<String>,
}

/// The review running now; one that sees another number has been overtaken by a new scan and stops.
static REVIEW: AtomicU64 = AtomicU64::new(0);

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

fn root() -> PathBuf {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--root" {
            return args.next().map(PathBuf::from).unwrap_or_else(home);
        }
    }
    home()
}

fn total<'a>(items: impl Iterator<Item = &'a Item>) -> u64 {
    items.fold(0_u64, |sum, i| sum.saturating_add(i.size))
}

impl State {
    #[must_use]
    pub fn new() -> Self {
        let state=Self {
            deep:Signal::new(std::env::args_os().any(|arg|arg=="--deep")),
            scheduled:Signal::new(false),weekly:Signal::new(true),
            scan_request:Signal::new(None),
            explorer: explorer::Explorer::new(),
            browse: Signal::new(None),
            items: Signal::new(Vec::new()),
            selected: Signal::new(BTreeSet::new()),
            phase: Signal::new(Phase::Idle),
            message: Signal::new(String::new()),
            reading: Signal::new(String::new()),
            steps: Signal::new((0, 1)),
            freed: Signal::new(0),
            disk: Signal::new((0, 0)),
            dirs: Signal::new((home(), root())),
            group: Signal::new(None),
            filter: Signal::new(None),
            full_access: Signal::new(true),
            claude: Signal::new(claude::Status::Unknown),
            notes: Signal::new(HashMap::new()),
            summary: Signal::new(String::new()),
        };
        let sender=gui::mailbox(move |()|if state.phase.get_untracked()==Phase::Idle{state.start_scan()});
        state.scan_request.update(|s|*s=Some(sender));
        let epoch=Signal::new(0u64);
        gui::reactive::Effect::new(move||{
            let _=epoch.get();
            let weekly=state.weekly.get();
            if state.scheduled.get() {
                let delay=std::time::Duration::from_secs(86400 * if weekly {7} else {1});
                gui::clock::after(delay,move||{
                    if state.phase.get_untracked()==Phase::Idle && state.selected.with_untracked(BTreeSet::is_empty) {state.scan();}
                    epoch.update(|v|*v=v.wrapping_add(1));
                });
            }
        });
        state
    }

    fn group_total(self, group: Option<&'static str>) -> u64 {
        self.items.with(|items| total(items.iter().filter(|i| group.is_none_or(|g| i.group == g))))
    }

    fn selected_total(self) -> u64 {
        let selected = self.selected.get();
        self.items.with(|items| {
            let paths:BTreeSet<_>=items.iter().filter(|i|selected.contains(&i.id) && i.path.is_absolute()).map(|i|i.path.as_path()).collect();
            total(items.iter().filter(|i| selected.contains(&i.id) && !i.path.ancestors().skip(1).any(|p|paths.contains(p))))
        })
    }

    /// Whether `item` is on the page shown.
    fn shows(self, item: &Item) -> bool {
        self.group.get().is_none_or(|g| item.group == g) && self.filter.get().is_none_or(|r| item.risk == r)
    }

    fn safe_selection(self) -> CheckedState {
        self.items.with(|items| self.selected.with(|ids| {
            appearance::selection(items.iter().filter(|item|item.risk==Risk::Safe && self.shows(item)).map(|item|ids.contains(&item.id)))
        }))
    }

    fn tick_safe(self, on: bool) {
        self.items.with(|items| {
            self.selected.update(|selected| {
                for item in items.iter().filter(|i| i.risk == Risk::Safe && self.shows(i)) {
                    if on {
                        selected.insert(item.id.clone());
                    } else {
                        selected.remove(&item.id);
                    }
                }
            });
        });
    }

    pub fn scan(self) {self.scan_request.with_untracked(|s|{if let Some(s)=s {s.send(()).ok();}});}
    fn start_scan(self) {
        self.explorer.load(self.dirs.get_untracked().1);
        self.phase.set(Phase::Scanning);
        self.items.set(Vec::new());
        self.selected.set(BTreeSet::new());
        self.message.set(String::new());
        self.reading.set(String::new());
        self.steps.set((0, 1));
        REVIEW.fetch_add(1, Ordering::SeqCst);
        self.claude.set(claude::Status::Unknown);
        self.notes.set(HashMap::new());
        self.summary.set(String::new());
        let inbox = gui::mailbox(move |msg: Msg| match msg {
            Msg::Reading(path) => self.reading.set(path),
            Msg::Step(done, all) => self.steps.set((done, all)),
            Msg::Disk(all, free) => self.disk.set((all, free)),
            Msg::Cleaned { .. } => {}
            Msg::Found(item) => {
                if item.risk == Risk::Safe {
                    self.selected.update(|s| {
                        s.insert(item.id.clone());
                    });
                }
                self.items.update(|items| {
                    let at = items.partition_point(|i| i.size >= item.size);
                    items.insert(at, item);
                });
            }
        });
        let (home, root) = self.dirs.get_untracked();
        let full = access::granted(&home);
        let scan = if self.deep.get_untracked() { scan::deep } else { scan::all };
        self.full_access.set(full);
        gui::spawn(
            move |cancel| {
                let stop = || cancel.is_cancelled();
                if let Some((all, free)) = scan::volume(&home) {
                    inbox.send(Msg::Disk(all, free)).ok();
                }
                scan(&home, &root, full, &stop, &mut |event| {
                    let msg = match event {
                        scan::Event::Reading(path) => Msg::Reading(path.display().to_string()),
                        scan::Event::Step(done, all) => Msg::Step(done, all),
                        scan::Event::Found(item) => Msg::Found(item),
                    };
                    inbox.send(msg).ok();
                });
            },
            move |()| {
                self.phase.set(Phase::Idle);
                self.reading.set(String::new());
                self.review();
            },
        );
    }

    /// Hand what the scan found to Claude Code, when it is installed and logged in, and take in its review.
    fn review(self) {
        let run = REVIEW.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let current = move || REVIEW.load(Ordering::SeqCst) == run;
        let items = self.items.get_untracked();
        if items.is_empty() {
            return;
        }
        let home = self.dirs.get_untracked().0;
        self.claude.set(claude::Status::Checking);
        let inbox = gui::mailbox(move |status: claude::Status| {
            if current() {
                self.claude.set(status);
            }
        });
        gui::spawn(
            move |cancel| {
                let found = claude::detect(&home)?;
                inbox.send(claude::Status::Thinking(found.version.clone())).ok();
                let stop = || cancel.is_cancelled() || !current();
                claude::review(&found, &items, &home, &stop).map_err(claude::Status::Failed)
            },
            move |outcome: Result<claude::Advice, claude::Status>| {
                if !current() {
                    return;
                }
                match outcome {
                    Ok(advice) => self.take_advice(advice),
                    Err(status) => self.claude.set(status),
                }
            },
        );
    }

    /// Claude's review, applied. Its word makes an item more cautious, never less: an item ticked because the rules
    /// call it safe is unticked when Claude says to keep it, and nothing is ticked on Claude's word.
    fn take_advice(self, advice: claude::Advice) {
        let claude::Advice { notes, suggested, summary, .. } = advice;
        let keep: Vec<String> = self.items.with_untracked(|items| {
            items
                .iter()
                .filter(|i| i.risk == Risk::Safe && notes.get(&i.id).is_some_and(|n| n.verdict == Verdict::Keep))
                .map(|i| i.id.clone())
                .collect()
        });
        if !keep.is_empty() {
            self.selected.update(|selected| {
                for id in &keep {
                    selected.remove(id);
                }
            });
        }
        let status = claude::Status::Done { notes: notes.len().saturating_sub(suggested.len()), suggested: suggested.len() };
        self.items.update(|items| {
            for item in suggested {
                if !items.iter().any(|i| i.id == item.id) {
                    let at = items.partition_point(|i| i.size >= item.size);
                    items.insert(at, item);
                }
            }
        });
        self.notes.set(notes);
        self.summary.set(summary);
        self.claude.set(status);
    }

    /// Delete the ticked items and take them off the list; nothing is scanned again.
    fn clean(self) {
        let chosen: Vec<Item> = {
            let selected = self.selected.get();
            self.items.with(|items| items.iter().filter(|i| selected.contains(&i.id)).cloned().collect())
        };
        if chosen.is_empty() {
            return;
        }
        let paths:BTreeSet<_>=chosen.iter().filter(|i|i.path.is_absolute()).map(|i|i.path.clone()).collect();
        if chosen.iter().any(|i| matches!(&i.removal,crate::Removal::ReviewedFile{keep:Some(p),..} if p.ancestors().any(|a|paths.contains(a)))) {
            self.message.set("Keep one original copy outside the selection.".into());return;
        }
        let chosen:Vec<_>=chosen.into_iter().filter(|i|!i.path.ancestors().skip(1).any(|p|paths.contains(p))).collect();
        let count = chosen.len();
        self.steps.set((0, count));
        self.freed.set(0);
        self.reading.set(chosen[0].name.clone());
        self.phase.set(Phase::Cleaning);
        self.message.set(String::new());
        let home = self.dirs.get_untracked().0;
        let inbox = gui::mailbox(move |msg: Msg| match msg {
            Msg::Reading(name) => self.reading.set(name),
            Msg::Disk(all, free) => self.disk.set((all, free)),
            Msg::Cleaned { count: done, freed } => {
                self.steps.set((done, count));
                self.freed.set(freed);
            }
            Msg::Step(..) | Msg::Found(_) => {}
        });
        gui::spawn(
            move |_| {
                let before = scan::volume(&home);
                let mut recovered = 0_u64;
                let outcomes: Vec<Outcome> = chosen
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        inbox.send(Msg::Reading(item.name.clone())).ok();
                        let report = clean::remove(item, &home);
                        let left = if report.failed.is_empty() { 0 } else { clean::left(item) };
                        recovered = recovered.saturating_add(report.freed);
                        inbox.send(Msg::Cleaned { count: index + 1, freed: recovered }).ok();
                        Outcome { id: item.id.clone(), report, left }
                    })
                    .collect();
                let after = scan::volume(&home);
                if let Some((all, free)) = after {
                    inbox.send(Msg::Disk(all, free)).ok();
                }
                (outcomes, before.zip(after).map(|((_, a), (_, b))| i128::from(b) - i128::from(a)))
            },
            move |(outcomes, change): (Vec<Outcome>, Option<i128>)| {
                let result = change.map_or_else(|| "Cleanup finished".to_owned(), |delta| {
                    let sign = if delta < 0 { "−" } else { "+" };
                    format!("Home volume free space {sign}{}", bytes(delta.unsigned_abs() as u64))
                });
                let root=self.explorer.root.get_untracked();
                self.explorer.invalidate();
                if !root.as_os_str().is_empty(){self.explorer.load(root);}
                let failed: Vec<&String> = outcomes.iter().flat_map(|o| &o.report.failed).collect();
                self.message.set(match failed.first() {
                    None => result,
                    Some(first) => format!("{result} · {} failed: {first}", failed.len()),
                });
                self.items.update(|items| {
                    for o in &outcomes {
                        if o.left == 0 {
                            items.retain(|i| i.id != o.id && !(i.path.is_absolute() && i.path.starts_with(std::path::Path::new(&o.id))));
                        } else if let Some(i) = items.iter_mut().find(|i| i.id == o.id) {
                            i.size = o.left;
                        }
                    }
                });
                self.selected.set(BTreeSet::new());
                self.reading.set(String::new());
                self.phase.set(Phase::Idle);
            },
        );
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

const BACKGROUND: u32 = 0x14192b;
const SIDEBAR: u32 = 0x181d31;
const CARD: u32 = 0x20263b;
const RAISED: u32 = 0x393a65;
const LINE: u32 = 0x393f57;
const TEXT: u32 = 0xf5f5fb;
const ACCENT: u32 = 0xc2a1ff;
const MUTED: u32 = 0xb7bfd3;

fn hex(rgb: u32) -> Color {
    Color::hex(rgb)
}

/// A group's name on screen, icon, colour, and what it holds.
fn look(group: &str) -> (&'static str, Icon, u32) {
    match group {
        catalog::SYSTEM => ("App Caches", Icon::Archive, 0x97b9ef),
        catalog::DEV => ("Dev Tools", Icon::Terminal, 0xb2a4db),
        catalog::PROJECTS => ("Projects", Icon::FolderCode, 0x82bca9),
        catalog::DOCKER => ("Docker", Icon::Layers, 0x83bac8),
        catalog::AI => ("AI Models", Icon::Brain, 0xca98c9),
        catalog::APPS => ("App Data", Icon::Folder, 0xd8ad93),
        catalog::SUGGESTED => ("Suggested", Icon::Sparkles, ACCENT),
        _ => ("Installers", Icon::Download, 0xd4be88),
    }
}

const CHECK_FIRST: [&str; 3] = [catalog::AI, catalog::APPS, catalog::INSTALLERS];

fn needs_review(group: &str) -> bool {
    group == catalog::PROJECTS || group == catalog::SUGGESTED || CHECK_FIRST.contains(&group)
}

/// The Suggested group is shown once Claude has suggested something, or while its page is open.
fn has_suggestions(state: State) -> bool {
    state.group.get() == Some(catalog::SUGGESTED)
        || state.items.with(|items| items.iter().any(|i| i.group == catalog::SUGGESTED))
}

fn verdict_color(verdict: Verdict) -> u32 {
    match verdict {
        Verdict::Safe => 0x76dab1,
        Verdict::Review => 0xf1ba79,
        Verdict::Keep => 0xff8c91,
    }
}

fn label(content: impl Into<String>, size: f32) -> gui::Text {
    text(content).text_size(size).line_height((size * 1.4).round())
}

fn live(content: impl Fn() -> String + 'static, size: f32) -> gui::Text {
    text_bound(content).text_size(size).line_height((size * 1.4).round())
}

fn flex_row() -> gui::Div {
    div().display(Display::Flex).align_items(Align::Center)
}

fn flex_column() -> gui::Div {
    div().display(Display::Flex).flex_direction(FlexDirection::Column)
}

/// Takes what is left of a row, and lets its text truncate.
fn rest() -> gui::Div {
    flex_column().flex_grow(1.0).flex_basis(0.0).min_width(0.0)
}

fn tile(group: &str) -> gui::Div {
    let (_, glyph, color) = look(group);
    flex_row()
        .width(32.0)
        .height(32.0)
        .flex_shrink(0.0)
        .radius(8.0)
        .justify_content(Justify::Center)
        .background(hex(RAISED))
        .child(icon(glyph).size(17.0).text_color(hex(color)))
}

fn pill(content: &'static str, ink: u32, paper: u32) -> gui::Div {
    flex_row()
        .flex_shrink(0.0)
        .height(20.0)
        .padding_left(7.0)
        .padding_right(7.0)
        .radius(5.0)
        .background(hex(paper))
        .child(label(content, 12.0).text_color(hex(ink)))
}

fn nav(state: State, group: Option<&'static str>) -> Element {
    let (name, glyph) = group.map_or(("Overview", Icon::House), |g| (look(g).0, look(g).1));
    appearance::nav(move || {
        let current = state.group.get();
        let selected = match group {
            Some(group) => current == Some(group),
            None => current != Some(catalog::SUGGESTED),
        };
        selected && !state.explorer.active.get() && state.browse.get().is_none()
    })
        .focusable()
        .role(gui::Role::Button)
        .on_click(move |_| {
            state.browse.set(None);
            state.explorer.leave();
            state.filter.set(None);
            state.group.set(group);
        })
        .child(icon(glyph).size(22.0).stroke_width(1.8).text_color(hex(group.map_or(0xe5e5f8, |g| look(g).2))))
        .child(rest().child(label(name, 13.0).text_size(move ||if dashboard::wide(){17.0}else{13.0}).truncate(true)))
        .child(
            live(move || group.map_or_else(String::new, |g| {
                    let size = state.group_total(Some(g));
                    if size == 0 { String::new() } else { bytes(size) }
                }), 12.0)
                .text_color(hex(MUTED)),
        )
        .into_element()
}

fn sidebar(state: State) -> Element {

    flex_column()
        .width(move ||if dashboard::wide(){229.0}else{180.0})
        .flex_shrink(0.0)
        .padding(12.0)
        .gap(2.0)
        .background(hex(SIDEBAR)).background_image(dashboard::surface(0x252b45,0x1b2139)).border_right(1.0).border_color(hex(LINE))
        .child(
            flex_row()
                .height(move||if dashboard::wide(){60.0}else{48.0})
                .flex_shrink(0.)
                .gap(9.0)
                .padding_left(6.0)
                .child(
                    dashboard::drive_icon(42.0,true),
                )
                .child(label("Disk Scout", 20.0).font_weight(650)),
        )
        .child(
            scroll_area().flex_grow(1.).flex_basis(0.).min_height(0.).child(
                flex_column().gap(2.)
                    .child(nav(state, None))
                    .children(files::NAV[..6].iter().copied().map(|p| files::nav(state, p)))
                    .child(div().height(1.).background(hex(LINE)))
                    .child(files::nav(state, files::Page::Settings))
                    .child(show(move || has_suggestions(state), move || nav(state, Some(catalog::SUGGESTED)))),
            ),
        )
        .child(show(move || !state.claude.with(|s| s.line().is_empty()), move || claude_status(state)))
        .child(show(
            move || !state.full_access.get(),
            || {
                flex_row()
                    .height(40.0)
                    .gap(9.0)
                    .padding_left(12.0)
                    .radius(10.0)
                    .focusable()
                    .role(gui::Role::Button)
                    .background(hex(RAISED))
                    .on_click(|_| {
                        access::open_settings();
                        if let Ok(exe) = std::env::current_exe()
                            && let Some(app) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))
                        {
                            access::reveal(app);
                        }
                    })
                    .child(icon(Icon::ShieldAlert).size(16.0).text_color(hex(0xf1ba79)))
                    .child(label("Full Disk Access", 13.0))
            },
        ))
        .into_element()
}

fn confirm_clean(state: State) -> Element {
    alert_dialog("Delete selected items?", |panel| {
        panel
            .description("These items will be permanently deleted.")
            .child(
                flex_row()
                    .gap(12.0)
                    .padding(14.0)
                    .radius(10.0)
                    .background(hex(CARD))
                    .child(icon(Icon::Trash2).size(20.0).text_color(hex(0xf5af99)))
                    .child(rest().child(live(
                        move || {
                            let count = state.selected.with(BTreeSet::len);
                            format!("{count} {} selected", if count == 1 { "item" } else { "items" })
                        },
                        14.0,
                    )))
                    .child(live(move || bytes(state.selected_total()), 19.0).font_weight(600)),
            )
            .footer(|f| f.cancel("Cancel").action("Delete", move |()| state.clean()))
    })
    .trigger(
        button(ButtonVariant::Default, ButtonSize::Default).height(move||if dashboard::wide(){47.}else{32.}).width(move||if dashboard::wide(){214.}else{132.}).padding_left(22.).padding_right(22.)
            .disabled(move || state.phase.get() != Phase::Idle || state.selected.with(BTreeSet::is_empty))
            .background_image(appearance::iris()).border(1.).border_color(hex(0xa18af0)).radius(11.).text_color(hex(0xffffff))
            .icon_start(icon(Icon::Trash2).size(19.0).stroke_width(1.8))
            .child(live(move || if dashboard::wide() {format!("Clean Up {}",bytes(state.selected_total()))} else {"Clean Selected".into()},14.0)),
    ).into_element()
}

fn header(state: State) -> Element {
    let busy = move || state.phase.get() != Phase::Idle;
    let subtitle = move || match state.phase.get() {
        Phase::Scanning => format!("Scanning {}", state.reading.get()),
        Phase::Cleaning => format!("Deleting {}", state.reading.get()),
        Phase::Idle => {
            let count = state.selected.with(BTreeSet::len);
            let message = state.message.get();
            if !message.is_empty() {
                message
            } else if count > 0 {
                format!("{count} selected · {}", bytes(state.selected_total()))
            } else {
                let found = state.items.with(|items| items.iter().filter(|i| state.shows(i)).count());
                if state.group.get().is_none() {"See what’s taking up space, explore your files, and safely free up room.".into()}
                else {format!("{found} items · {} estimated", bytes(state.group_total(state.group.get())))}
            }
        }
    };
    flex_row()
        .padding_left(move ||if dashboard::wide(){16.0}else{0.0}).height(move ||if dashboard::wide(){64.0}else{48.0})
        .flex_shrink(0.0)
        .gap(10.0)
        .child(
            rest()
                .child(
                    live(move || state.group.get().map_or("Your Disk at a Glance", |g| look(g).0).to_owned(), 24.0).text_size(move||if dashboard::wide(){34.0}else{23.0}).line_height(move||if dashboard::wide(){42.0}else{30.0}).font_weight(670),
                )
                .child(
                    flex_row()
                        .height(move||if dashboard::wide(){24.0}else{18.0})
                        .gap(6.0)
                        .child(show(busy, || spinner().size(12.0)))
                        .child(rest().child(live(move || if dashboard::wide() && state.group.get().is_none() && state.phase.get()==Phase::Idle && state.message.with(String::is_empty) {"See what’s taking up space, explore your files, and safely free up room.".into()} else {subtitle()},12.0).text_size(move||if dashboard::wide(){17.0}else{12.0}).line_height(move||if dashboard::wide(){23.0}else{17.0}).truncate(true).text_color(hex(MUTED)))),
                ),
        )
        .child(
            button(ButtonVariant::Outline, ButtonSize::Default)
                .disabled(busy)
                .on_click(move |_| state.scan())
                .icon_start(icon(Icon::RefreshCw).size(15.0))
                .child("Scan"),
        )
        .child(show(move || state.group.get().is_some(), move || confirm_clean(state)))
        .into_element()
}

/// Draw the same instrument for volume usage and cleanup progress.
fn dial(percent: impl Fn() -> Option<u8> + Copy + 'static, caption: &'static str) -> Element {
    const MARKS: usize = 70;
    const SIZE: f32 = 126.0;
    let dial = dynamic_view(
        percent,
        |value| {
            let lit = (usize::from(value.unwrap_or(0)) * MARKS + 50) / 100;
            let mut marks = Vec::with_capacity(MARKS + 1);
            for n in 0..MARKS {
                let angle = std::f32::consts::TAU * n as f32 / MARKS as f32;
                let (x, y) = angle.sin_cos();
                let center = SIZE / 2.0;
                let inner = if n % 5 == 0 { 44.0 } else { 48.0 };
                let color = if n < lit { 0xf8f6ff } else { 0x403aa6 };
                marks.push(
                    gui::Path::builder()
                        .move_to(center + inner * x, center - inner * y)
                        .line_to(center + 60.0 * x, center - 60.0 * y)
                        .stroke(hex(color), 2.4),
                );
            }
            marks.push(gui::Path::circle(SIZE / 2.0, SIZE / 2.0, 38.0).stroke(hex(0x968ff3), 1.0));
            gui::figures(marks).width(SIZE).height(SIZE)
        },
    );
    flex_column()
        .width(SIZE)
        .height(SIZE)
        .flex_shrink(0.0)
        .child(dial)
        .child(
            flex_column()
                .position(Position::Absolute)
                .inset(0.0)
                .align_items(Align::Center)
                .justify_content(Justify::Center)
                .child(
                    live(
                        move || percent().map_or_else(|| "—".to_owned(), |p| format!("{p}%")),
                        22.0,
                    )
                    .font_weight(650),
                )
                .child(label(caption, 11.0)),
        )
        .into_element()
}

fn overview_line(state: State, group: &'static str) -> Element {
    let detail = move || {
        state.items.with(|items| {
            let mine = || items.iter().filter(|i| i.group == group);
            let safe = total(mine().filter(|i| i.risk == Risk::Safe));
            if safe > 0 {
                format!("{} safe to clean", bytes(safe))
            } else {
                format!("{} items", mine().count())
            }
        })
    };
    flex_row()
        .height(48.0)
        .flex_shrink(0.0)
        .gap(12.0)
        .padding_left(14.0)
        .padding_right(16.0)
        .focusable()
        .role(gui::Role::Button)
        .on_click(move |_| {
            state.group.set(Some(group));
        })
        .child(tile(group))
        .child(
            rest()
                .child(
                    flex_row()
                        .gap(8.0)
                        .child(label(look(group).0, 14.0).font_weight(550))
                        .child(if needs_review(group) {
                            pill("Review first", 0xf1ba79, 0x352536).into_element()
                        } else {
                            div().into_element()
                        }),
                )
                .child(live(detail, 12.0).text_color(hex(MUTED))),
        )
        .child(
            flex_column()
                .width(82.0)
                .flex_shrink(0.0)
                .align_items(Align::End)
                .gap(4.0)
                .child(live(move || bytes(state.group_total(Some(group))), 14.0).font_weight(550))
                .child(
                    div().width(82.0).height(3.0).radius(1.5).background(hex(LINE)).child(
                        div()
                            .height(3.0)
                            .radius(1.5)
                            .width(move || {
                                Length::Fraction(
                                    state.group_total(Some(group)) as f32 / state.group_total(None).max(1) as f32,
                                )
                            })
                            .background(hex(look(group).2)),
                    ),
                ),
        )
        .child(icon(Icon::ChevronRight).size(12.0).text_color(hex(MUTED)))
        .into_element()
}

/// What of the used space none of the groups holds.
fn everything_else(state: State) -> Element {
    flex_row().height(30.0).gap(8.0).focusable().role(gui::Role::Button)
        .on_click(move |_| state.explorer.open(state))
        .child(icon(Icon::Ellipsis).size(16.0)).child(rest().child(label("Everything else",13.0).truncate(true)))
        .child(icon(Icon::ChevronRight).size(14.0)).into_element()
}

fn tidy(path: &std::path::Path, home: &std::path::Path) -> String {
    path.strip_prefix(home).map_or_else(|_| path.display().to_string(), |rest| format!("~/{}", rest.display()))
}

fn card(state: State, item: Item) -> Element {
    let id = item.id.clone();
    let row_id = id.clone();
    let highlight_id = id.clone();
    let checkbox_id = id.clone();
    let note_id = id.clone();
    let key = id.clone();
    let home = state.dirs.get_untracked().0;
    let size = move || state.items.with(|items| items.iter().find(|i| i.id == key).map_or(0, |i| i.size));
    let detail = match catalog::about(&item.name) {
        Some(about) => about.to_owned(),
        None if item.path.is_absolute() => tidy(&item.path, &home),
        None => "Not used by any container".to_owned(),
    };
    let reveal = item.path.is_absolute().then(|| item.path.clone());
    let badge = if item.risk == Risk::Safe {
        pill("Safe to Clean", 0x76dab1, 0x163129)
    } else {
        pill("Check First", 0xf1ba79, 0x352536)
    };
    flex_row()
        .height(68.0)
        .flex_shrink(0.0)
        .gap(12.0)
        .padding_left(14.0)
        .padding_right(14.0)
        .border_bottom(1.0)
        .border_color(hex(LINE))
        .background(move || if state.selected.with(|s| s.contains(&highlight_id)) { hex(0x282139) } else { hex(CARD) })
        .on_click(move |_| {
            state.selected.update(|selected| {
                if !selected.remove(&row_id) {
                    selected.insert(row_id.clone());
                }
            });
        })
        .child(
            appearance::check(move||state.selected.with(|s|s.contains(&id)).into())
                .on_change(move |on: bool| {
                    state.selected.update(|s| {
                        if on {
                            s.insert(checkbox_id.clone());
                        } else {
                            s.remove(&checkbox_id);
                        }
                    });
                }),
        )
        .child(
            rest()
                .gap(2.0)
                .child(label(item.name.clone(), 14.0).font_weight(550).truncate(true))
                .child(label(detail, 12.0).truncate(true).text_color(hex(MUTED)))
                .child(show(
                    {
                        let id = note_id.clone();
                        move || state.notes.with(|notes| notes.contains_key(&id))
                    },
                    move || note_line(state, note_id.clone()),
                )),
        )
        .child(div().width(64.0).flex_shrink(0.0).child(match reveal {
            Some(path) => button(ButtonVariant::Ghost, ButtonSize::Sm)
                .on_click(move |_| access::reveal(&path))
                .icon_start(icon(Icon::FolderSearch).size(14.0))
                .aria_label(Some(access::REVEAL_LABEL.to_owned()))
                .into_element(),
            None => div().into_element(),
        }))
        .child(
            flex_column()
                .width(104.0)
                .flex_shrink(0.0)
                .gap(4.0)
                .align_items(Align::End)
                .child(live(move || bytes(size()), 13.0))
                .child(badge),
        )
        .into_element()
}

/// Claude's word on the item `id`, under its name. Made again whenever the notes come or go.
fn note_line(state: State, id: String) -> Element {
    let Some(note) = state.notes.with_untracked(|notes| notes.get(&id).cloned()) else {
        return div().into_element();
    };
    let color = verdict_color(note.verdict);
    flex_row()
        .gap(5.0)
        .min_width(0.0)
        .child(icon(Icon::Sparkles).size(11.0).text_color(hex(color)))
        .child(
            rest().child(
                label(format!("{} · {}", note.verdict.label(), note.reason), 11.0).truncate(true).text_color(hex(color)),
            ),
        )
        .into_element()
}

/// Where Claude Code stands, at the foot of the sidebar.
fn claude_status(state: State) -> Element {
    flex_row()
        .gap(8.0)
        .padding(8.0)
        .padding_left(10.0)
        .child(
            show(move || state.claude.with(claude::Status::busy), || spinner().size(13.0))
                .or_else(|| icon(Icon::Sparkles).size(14.0).text_color(hex(ACCENT))),
        )
        .child(rest().child(live(move || state.claude.with(claude::Status::line), 12.0).text_color(hex(MUTED))))
        .into_element()
}

/// Claude's summary of the scan, on the overview.
fn claude_summary(state: State) -> Element {
    flex_row()
        .flex_shrink(0.0)
        .gap(12.0)
        .padding(14.0)
        .radius(14.0)
        .border(1.0)
        .border_color(hex(LINE))
        .background(hex(CARD))
        .child(tile(catalog::SUGGESTED))
        .child(
            rest()
                .gap(2.0)
                .child(label("Claude's take", 14.0).font_weight(550))
                .child(live(move || state.summary.get(), 12.0).text_color(hex(MUTED))),
        )
        .into_element()
}

fn chip(state: State, name: &'static str, filter: Option<Risk>) -> Element {
    let count = move || {
        let group = state.group.get();
        state.items.with(|items| {
            items.iter().filter(|i| group.is_none_or(|g| i.group == g) && filter.is_none_or(|r| i.risk == r)).count()
        })
    };
    button(
        move || if state.filter.get() == filter { ButtonVariant::Secondary } else { ButtonVariant::Ghost },
        ButtonSize::Sm,
    )
    .on_click(move |_| {
        state.filter.set(filter);
    })
    .child(text_bound(move || format!("{name}  {}", count())))
    .into_element()
}

fn scanning_view(state: State) -> Element {
    flex_column()
        .height(pct(100.0))
        .align_items(Align::Center)
        .justify_content(Justify::Center)
        .gap(14.0)
        .child(spinner().size(32.0))
        .child(live(move || format!("{} found", bytes(state.group_total(state.group.get()))), 18.0))
        .child(
            progress(move || {
                let (done, all) = state.steps.get();
                done as f32 / all.max(1) as f32 * 100.0
            })
            .width(280.0),
        )
        .into_element()
}

/// One group's cards. `each` is made inside, so it lives as long as the page does.
fn cards(state: State) -> Element {
    let shown = move || {
        let mut items = state.items.get();
        items.retain(|i| state.shows(i));
        items
    };
    scroll_area()
        .height(pct(100.0))
        .child(
            flex_column()
                .radius(10.0).overflow(Overflow::Hidden)
                .child(show(
                    move || state.items.with(|items| !items.iter().any(|i| state.shows(i))),
                    || {
                        flex_column()
                            .height(260.0)
                            .align_items(Align::Center)
                            .justify_content(Justify::Center)
                            .gap(8.0)
                            .child(icon(Icon::CircleCheck).size(40.0).text_color(hex(0x76dab1)))
                            .child(label("No matching items", 14.0).text_color(hex(MUTED)))
                    },
                ))
                .child(each(shown, |item| item.id.clone(), move |r| card(state, r.item_untracked()))),
        )
        .into_element()
}

fn category_menu(state: State) -> Element {
    shadcn::dropdown_menu()
        .child(shadcn::dropdown_menu_trigger(
            button(ButtonVariant::Outline, ButtonSize::Sm)
                .child("Categories")
                .icon_end(icon(Icon::ChevronDown).size(14.)),
        ))
        .child(shadcn::dropdown_menu_content().width(200.).children(
            GROUPS.iter().copied().filter(|g| *g != catalog::SUGGESTED).map(move |group| {
                let (name, glyph, color) = look(group);
                shadcn::dropdown_menu_item(name, shadcn::MenuItem::default())
                    .on_select(move |_| {
                        state.filter.set(None);
                        state.group.set(Some(group));
                    })
                    .child(icon(glyph).size(16.).text_color(hex(color)))
                    .child(name)
            }),
        ))
        .into_element()
}

fn group_page(state: State) -> Element {
    flex_column()
        .height(pct(100.0))
        .gap(10.0)
        .child(
            flex_row()
                .height(74.0)
                .flex_shrink(0.0)
                .gap(14.0)
                .padding_left(16.0)
                .padding_right(16.0)
                .radius(12.0)
                .background(hex(CARD))
                .children(
                    [
                        (Risk::Safe, "Safe to clean", 0x82d1aa),
                        (Risk::Review, "Review first", 0xf1ba79),
                    ]
                    .map(|(risk, title, color)| {
                        rest().child(label(title, 12.0).text_color(hex(color))).child(
                            live(
                                move || {
                                    state.items.with(|items| {
                                        bytes(total(
                                            items
                                                .iter()
                                                .filter(|i| Some(i.group) == state.group.get() && i.risk == risk),
                                        ))
                                    })
                                },
                                22.0,
                            )
                            .font_weight(600),
                        )
                    }),
                ),
        )
        .child(
            flex_row()
                .height(32.0)
                .flex_shrink(0.0)
                .gap(6.0)
                .child(chip(state, "All", None))
                .child(chip(state, "Safe to Clean", Some(Risk::Safe)))
                .child(chip(state, "Check First", Some(Risk::Review)))
                .child(div().flex_grow(1.))
                .child(category_menu(state)),
        )
        .child(
            flex_row()
                .height(24.0)
                .flex_shrink(0.0)
                .gap(10.0)
                .padding_left(14.0)
                .child(
                    appearance::check(move||state.safe_selection())
                        .on_change(move |on: bool| state.tick_safe(on)),
                )
                .child(label("Select All Safe", 13.0)),
        )
        .child(
            div().flex_grow(1.0).flex_basis(0.0).min_height(0.0).child(
                show(
                    move || state.phase.get() == Phase::Scanning,
                    move || scanning_view(state),
                )
                .or_else(move || cards(state)),
            ),
        )
        .into_element()
}

fn deleting_view(state: State) -> Element {
    flex_column()
        .height(pct(100.0))
        .width(pct(100.0))
        .padding(20.0)
        .justify_content(Justify::Center)
        .align_items(Align::Center)
        .background(hex(BACKGROUND))
        .text_color(hex(TEXT))
        .child(
            flex_column()
                .width(pct(100.0))
                .max_width(540.0)
                .gap(12.0)
                .child(label("Deleting selected items", 24.0).font_weight(600))
                .child(
                    flex_row()
                        .padding(18.0)
                        .gap(16.0)
                        .radius(16.0)
                        .background(hex(ACCENT))
                        .text_color(hex(0xffffff))
                        .child(
                            rest()
                                .child(label("Estimated size removed", 14.0))
                                .child(live(move || bytes(state.freed.get()), 40.0).font_weight(650))
                                .child(live(
                                    move || {
                                        let (done, total) = state.steps.get();
                                        format!("{done} of {total} processed")
                                    },
                                    13.0,
                                )),
                        )
                        .child(dial(
                            move || {
                                let (done, total) = state.steps.get();
                                (total > 0).then(|| (done as u128 * 100 / total as u128).min(100) as u8)
                            },
                            "done",
                        )),
                )
                .child(
                    flex_row()
                        .gap(12.0)
                        .padding(16.0)
                        .radius(12.0)
                        .background(hex(CARD))
                        .child(spinner().size(18.0))
                        .child(
                            rest().child(label("Current task", 12.0).text_color(hex(MUTED))).child(
                                live(
                                    move || {
                                        let (done, total) = state.steps.get();
                                        if done == total {
                                            "Updating disk space".to_owned()
                                        } else {
                                            state.reading.get()
                                        }
                                    },
                                    15.0,
                                )
                                .truncate(true),
                            ),
                        ),
                ),
        )
        .into_element()
}

/// The whole window.
#[must_use]
pub fn app(state: State) -> Element {
    // Keep the view that started the job mounted until its completion callback runs.
    div()
        .width(pct(100.0))
        .height(pct(100.0))
        .background(hex(BACKGROUND))
        .child(browser_view(state))
        .child(show(
            move || state.phase.get() == Phase::Cleaning,
            move || deleting_view(state),
        ))
        .into_element()
}

fn browser_view(state: State) -> Element {
    let page = show(move || state.group.get().is_none(), move || dashboard::overview(state)).or_else(move || group_page(state));
    flex_row()
        .display(move || if state.phase.get() == Phase::Cleaning { Display::None } else { Display::Flex })
        .align_items(Align::Stretch)
        .width(pct(100.0))
        .height(pct(100.0))
        .background(hex(BACKGROUND)).background_image(appearance::gradient(137.,[(0.,0x232c4d),(0.50,0x171f36),(1.,0x101425)]))
        .text_color(hex(TEXT))
        .child(sidebar(state))
        .child(
            rest()
                .padding(move ||if dashboard::wide(){24.0}else{20.0})
                .gap(16.0)
                .child(show(move || state.explorer.active.get(), move || explorer::page(state)))
                .child(show(move || state.browse.get().is_some() && !state.explorer.active.get(),move || files::page(state)))
                .child(
                    flex_column().gap(16.0).height(pct(100.0))
                        .display(move || if state.explorer.active.get() || state.browse.get().is_some() { Display::None } else { Display::Flex })
                        .child(header(state))
                        .child(div().flex_grow(1.0).flex_basis(0.0).min_height(0.0).child(page))
                ),
        )
        .into_element()
}
