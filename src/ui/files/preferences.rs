use super::workspace::{card, menu, title};
use super::*;
use crate::ui::settings::Preferences;

fn row(name: &str, detail: &str, control: impl IntoElement) -> gui::Div {
    flex_row()
        .gap(14.)
        .padding(14.)
        .child(
            rest()
                .gap(4.)
                .child(title(name, 16.))
                .child(label(detail, 14.).text_color(hex(MUTED))),
        )
        .child(control.into_element())
}

pub(super) fn settings(state: State) -> Element {
    let saved = Preferences::current(state);
    let folder = Signal::new(saved.folder.display().to_string());
    let deep = Signal::new(saved.deep);
    let scheduled = Signal::new(saved.scheduled);
    let weekly = Signal::new(saved.weekly);
    let feedback = Signal::new(String::new());
    let mut entry = flex_row().gap(8.).child(
        rest().child(
            shadcn::input()
                .model(folder)
                .placeholder("Absolute folder path")
                .height(38.),
        ),
    );
    #[cfg(target_os = "macos")]
    {
        entry = entry.child(button(ButtonVariant::Outline, ButtonSize::Sm).child("Browse…").on_click(move |_| {
            gui::spawn(move |_| std::process::Command::new("/usr/bin/osascript")
                .args(["-e", "POSIX path of (choose folder with prompt \"Choose the scan folder\")"])
                .output().ok().filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok()),
                move |result| if let Some(path) = result { folder.set(path.trim_end_matches('\n').to_string()); });
        }));
    }
    let target = card().padding(18.).gap(10.)
        .child(title("Scan Target", 20.))
        .child(label("Used for the storage map and project search. System cleanup also checks known locations in your home folder.", 14.).text_color(hex(MUTED)))
        .child(entry);
    let scan = card().child(row(
        "Deep scan",
        "Search nested projects for rebuildable files on the next scan.",
        shadcn::switch()
            .model(deep)
            .class(|v| v.aria_label(Some("Deep scan".into()))),
    ));
    let schedule = card()
        .child(row(
            "Scheduled scan",
            "Runs while Disk Scout is open, idle and has no files selected.",
            shadcn::switch()
                .model(scheduled)
                .class(|v| v.aria_label(Some("Scheduled scan".into()))),
        ))
        .child(show(
            move || scheduled.get(),
            move || {
                row(
                    "Frequency",
                    "Counted from when the schedule starts.",
                    menu(
                        vec!["Weekly".into(), "Daily".into()],
                        move || if weekly.get() { "Weekly" } else { "Daily" }.into(),
                        move |v| weekly.set(v == "Weekly"),
                        128.,
                    ),
                )
            },
        ));
    let save = button(ButtonVariant::Default, ButtonSize::Sm)
        .child("Save settings")
        .on_click(move |_| {
            let prefs = Preferences {
                folder: PathBuf::from(folder.get_untracked()),
                deep: deep.get_untracked(),
                scheduled: scheduled.get_untracked(),
                weekly: weekly.get_untracked(),
            };
            feedback.set(match prefs.save(state) {
                Ok(()) => "Settings saved. Folder and depth apply to the next scan.".into(),
                Err(e) => format!("Could not save: {e}"),
            });
        });
    scroll_area()
        .height(pct(100.))
        .child(
            flex_column()
                .max_width(800.)
                .gap(12.)
                .child(target)
                .child(scan)
                .child(schedule)
                .child(
                    flex_row()
                        .gap(10.)
                        .child(save)
                        .child(rest().child(live(move || feedback.get(), 14.))),
                ),
        )
        .into_element()
}
