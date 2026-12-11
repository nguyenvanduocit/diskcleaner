//! The window driven headless: a long list scrolls, and a running scan shows it is running.

use cleaner::ui::{Phase, State, app};
use cleaner::claude::{Note, Status, Verdict};
use cleaner::{Item, Removal, Risk, catalog};
use gui::Scenario;
use shadcn::theme::ThemeSpec;
use shadcn::{Scheme, VEGA, install};

fn scene(fill: usize, phase: Phase, page: Option<&'static str>) -> Scenario {
    let mut scene = Scenario::measuring(
        move || {
            install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
            let state = State::new();
            state.phase.set(phase);
            state.disk.set((228 << 30, 18 << 30));
            state.group.set(page);
            state.reading.set(std::env::temp_dir().join("com.example/blob").display().to_string());
            state.items.set(
                (0..fill)
                    .map(|n| Item {
                        id: format!("{n}"),
                        group: catalog::PROJECTS,
                        name: format!("Item number {n}"),
                        path: std::env::temp_dir().join(format!("projects/p{n}/node_modules")),
                        size: 1 << 30,
                        risk: Risk::Review,
                        removal: Removal::Whole,
                    })
                    .collect(),
            );
            app(state)
        },
        800,
        600,
        1.0,
    )
    .unwrap();
    scene.wait(std::time::Duration::from_millis(100));
    scene.frame("start").unwrap();
    scene
}

fn shot(scene: &mut Scenario, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shots");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    scene.shot(false).unwrap().save_png(path).unwrap();
}

#[test]
fn a_long_list_scrolls_and_the_header_stays() {
    let mut scene = scene(60, Phase::Idle, Some(catalog::PROJECTS));
    shot(&mut scene, "list");
    let before = scene.locate("Item number 0").unwrap();
    let title = scene.locate("Scan").unwrap();
    scene.hover(500.0, 300.0);
    assert!(scene.wheel(200.0) || scene.wheel(-200.0), "the wheel did nothing");
    scene.frame("scrolled").unwrap();
    shot(&mut scene, "scrolled");
    let after = scene.locate("Item number 0").ok();
    assert_ne!(after, Some(before), "the list did not move");
    assert_eq!(scene.locate("Scan").unwrap(), title);
}

#[test]
fn the_overview_stays_put_from_scanning_to_done() {
    let mut scanning = scene(3, Phase::Scanning, None);
    shot(&mut scanning, "scanning");
    let mut done = scene(3, Phase::Idle, None);
    shot(&mut done, "overview");
    for fixed in ["Scan", "Clean Selected", "Large Files", "Review first", "Downloads"] {
        assert_eq!(scanning.locate(fixed).unwrap(), done.locate(fixed).unwrap(), "{fixed} moved");
    }
}

#[test]
fn a_scanning_group_allows_reviewing_discovered_items() {
    let mut scene = scene(3, Phase::Scanning, Some(catalog::PROJECTS));
    scene.click_text("Item number 0").unwrap();
    scene.settle().unwrap();
    assert!(scene.click_text("Clean Selected").is_err());
    scene.click_text("Overview").unwrap();
    scene.settle().unwrap();
    scene.click_text("Projects").unwrap();
    scene.settle().unwrap();
    scene.locate("Item number 0").unwrap();
    scene.locate("Select All Safe").unwrap();
}

/// Frames until `done` holds, giving the job threads real time.
#[test]
fn clicking_an_item_toggles_its_selection() {
    let mut scene = scene(1, Phase::Idle, Some(catalog::PROJECTS));
    scene.click_text("Item number 0").unwrap();
    until(&mut scene, "the row is selected", |s| s.locate("1 selected · 1.0 GB").is_ok());
    scene.click_text("Item number 0").unwrap();
    until(&mut scene, "the row is deselected", |s| s.locate("1 items · 1.0 GB estimated").is_ok());
    // In the 800 px group view, the checkbox sits beneath Select All Safe.
    let (_, y) = scene.locate("Item number 0").unwrap();
    scene.click(222.0, y + 9.0);
    until(&mut scene, "the checkbox selects the row once", |s| s.locate("1 selected · 1.0 GB").is_ok());
}

fn until(scene: &mut Scenario, what: &str, done: impl Fn(&Scenario) -> bool) {
    for _ in 0..200 {
        scene.wait(std::time::Duration::from_millis(50));
        std::thread::sleep(std::time::Duration::from_millis(20));
        scene.frame("wait").unwrap();
        if done(scene) {
            return;
        }
    }
    shot(scene, "stuck");
    panic!("never: {what}");
}

#[test]
fn scanning_then_confirming_deletes_and_says_so() {
    let home = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp/ui-home"));
    std::fs::remove_dir_all(&home).ok();
    std::fs::create_dir_all(home.join(".cargo/registry/cache")).unwrap();
    std::fs::write(home.join(".cargo/registry/cache/old.log"), vec![0_u8; 100_000]).unwrap();
    let dirs = home.clone();
    let observed = std::rc::Rc::new(std::cell::Cell::new(None));
    let capture = observed.clone();
    let mut scene = Scenario::measuring(
        move || {
            install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
            let state = State::new();
            state.dirs.set((dirs.clone(), dirs));
            capture.set(Some(state.message));
            state.scan();
            app(state)
        },
        800,
        600,
        1.0,
    )
    .unwrap();
    until(&mut scene, "the scan ends", |s| s.locate("1 selected · 100.0 KB").is_ok());
    scene.click_text("Clean Selected").unwrap();
    until(&mut scene, "the dialog opens", |s| s.locate("Delete").is_ok());
    scene.wait(std::time::Duration::from_millis(500));
    scene.frame("dialog").unwrap();
    scene.locate("1 item selected").unwrap();
    shot(&mut scene, "confirm-deletion");
    scene.click_text("Delete").unwrap();
    until(&mut scene, "the result shows", |s| {
        observed.get().is_some_and(|message| {
            let value = message.get_untracked();
            value.starts_with("Home volume free space ") && s.locate(&value).is_ok()
        }) && !home.join(".cargo/registry/cache/old.log").exists()
    });
    shot(&mut scene, "cleaned");
}

/// A look at the window over this machine's own data. Scans only.
#[test]
#[ignore = "reads the real home folder"]
fn look_at_the_real_scan() {
    let mut scene = Scenario::measuring(
        move || {
            install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
            let state = State::new();
            state.scan();
            app(state)
        },
        960,
        680,
        1.0,
    )
    .unwrap();
    for _ in 0..40 {
        until(&mut scene, "tick", |_| true);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    scene.frame("real").unwrap();
    shot(&mut scene, "real");
}

/// The overview and a group page over this machine's data. Scans only.
#[test]
#[ignore = "reads the real home folder"]
fn look_at_a_real_group_page() {
    let mut scene = Scenario::measuring(
        move || {
            install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
            let state = State::new();
            state.group.set(Some(catalog::DEV));
            state.scan();
            app(state)
        },
        960,
        680,
        1.0,
    )
    .unwrap();
    for _ in 0..40 {
        until(&mut scene, "tick", |_| true);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    shot(&mut scene, "real-dev");
}

#[test]
fn the_sidebar_and_the_overview_open_a_group_and_back() {
    let mut scene = scene(3, Phase::Idle, None);
    let destinations = ["Overview", "Large Files", "Photos & Videos", "Apps", "Downloads", "Duplicates", "Old Files", "Settings"];
    let before = destinations.map(|name| scene.locate(name).unwrap());
    scene.click_text("Projects").unwrap();
    scene.settle().unwrap();
    scene.locate("Item number 0").unwrap();
    scene.locate("Select All Safe").unwrap();
    assert_eq!(before, destinations.map(|name| scene.locate(name).unwrap()));
    scene.click_text("Categories").unwrap();
    scene.settle().unwrap();
    scene.click_text("App Data").unwrap();
    scene.settle().unwrap();
    scene.locate("App Data").unwrap();
    assert_eq!(before, destinations.map(|name| scene.locate(name).unwrap()));
    scene.click_text("Overview").unwrap();
    scene.settle().unwrap();
    scene.locate("Everything else").unwrap();
    assert!(scene.locate("Item number 0").is_err());
    scene.click_text("3 items").unwrap();
    scene.settle().unwrap();
    scene.locate("Item number 2").unwrap();
}

#[test]
fn cleanup_shows_actual_progress_from_any_page() {
    let mut scene = Scenario::measuring(|| {
        install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
        let state = State::new();
        state.phase.set(Phase::Cleaning);
        state.group.set(Some(catalog::DEV));
        state.steps.set((3, 8));
        state.freed.set(2 << 30);
        state.reading.set("Cargo registry cache".to_owned());
        app(state)
    }, 800, 600, 1.0).unwrap();
    scene.frame("deleting").unwrap();
    for visible in ["3 of 8 processed", "2.0 GB", "37%", "Cargo registry cache"] {
        scene.locate(visible).unwrap();
    }
    shot(&mut scene, "deleting");
}

#[test]
fn claudes_review_shows_on_the_cards_the_overview_and_its_own_page() {
    let item = |id: &str, group: &'static str| Item {
        id: id.to_owned(),
        group,
        name: format!("Item {id}"),
        path: std::env::temp_dir().join(id),
        size: 1 << 30,
        risk: Risk::Review,
        removal: Removal::Whole,
    };
    let mut scene = Scenario::measuring(
        move || {
            install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
            let state = State::new();
            state.items.set(vec![item("kept", catalog::PROJECTS), item("offered", catalog::SUGGESTED)]);
            state.notes.set(
                [
                    ("kept", Verdict::Keep, "Active project, edited this week"),
                    ("offered", Verdict::Review, "Old simulator runtimes"),
                ]
                .into_iter()
                .map(|(id, verdict, reason)| (id.to_owned(), Note { verdict, reason: reason.to_owned() }))
                .collect(),
            );
            state.summary.set("Most space is in Rust toolchains.".to_owned());
            state.claude.set(Status::Done { notes: 1, suggested: 1 });
            app(state)
        },
        800,
        600,
        1.0,
    )
    .unwrap();
    scene.settle().unwrap();
    for shown in ["Claude's take", "Most space is in Rust toolchains.", "Claude reviewed 1 · 1 suggested"] {
        scene.locate(shown).unwrap();
    }
    shot(&mut scene, "claude-overview");
    scene.click_text("Projects").unwrap();
    scene.settle().unwrap();
    scene.locate("Claude: keep · Active project, edited this week").unwrap();
    scene.click_text("Suggested").unwrap();
    scene.settle().unwrap();
    scene.locate("Item offered").unwrap();
    scene.locate("Claude: check · Old simulator runtimes").unwrap();
    shot(&mut scene, "claude-suggested");
}

#[test]
fn explore_unknown_folder_then_return_to_cleanup() {
    let root = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp/ui-explore"));
    for (folder, count) in [("Projects", 18), ("Design library", 10), ("Downloads", 6), ("Documents", 4)] {
        let path = root.join(folder);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("sample"), vec![42; count * 4096]).unwrap();
    }
    let folder = root.join("Archived footage");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("clip.mov"), vec![51; 131072]).unwrap();
    let mut scene = Scenario::measuring(move || {
        install(ThemeSpec::default().theme().scheme(Scheme::Dark), VEGA);
        gui::component::on_mounted(|| gui::environment::set_window_size((1200.0, 780.0)));
        let state = State::new();
        state.dirs.set((root.clone(), root));
        app(state)
    }, 1200, 780, 1.0).unwrap();
    scene.frame("overview").unwrap();
    scene.click_text("Settings").unwrap();
    scene.settle().unwrap();
    scene.click_text("Explore storage").unwrap();
    until(&mut scene, "unknown folder measured", |s| s.locate("Archived footage").is_ok());
    shot(&mut scene, "explore");

    shot(&mut scene, "explore-wide");
    scene.click_text("Archived footage").unwrap();
    until(&mut scene, "drill down", |s| s.locate("clip.mov").is_ok());
    scene.click_text("Up").unwrap();
    until(&mut scene, "parent", |s| s.locate("Archived footage").is_ok());
    scene.click_text("Overview").unwrap();
    until(&mut scene, "cleanup", |s| s.locate("Your Disk at a Glance").is_ok());
}
