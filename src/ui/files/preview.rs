use super::{workspace::*, *};
#[cfg(target_os = "macos")]
use std::sync::{Mutex, OnceLock};

#[cfg(target_os = "macos")]
fn thumbnail(file: &Record, cancel: &gui::Cancel) -> Option<gui::ImageSource> {
    use std::collections::VecDeque;
    type Key = (PathBuf, u64, Option<std::time::SystemTime>);
    type Cache = VecDeque<(Key, Option<gui::ImageSource>)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    // Quick Look may launch a codec. Only one generator needs to run for the visible rows.
    static GENERATOR: Mutex<()> = Mutex::new(());
    let _guard = GENERATOR.lock().ok()?;
    if cancel.is_cancelled() {
        return None;
    }
    let key = (file.path.clone(), file.len, file.modified);
    let cache = CACHE.get_or_init(Default::default);
    if let Some((_, value)) = cache.lock().ok()?.iter().find(|(k, _)| k == &key) {
        return value.clone();
    }
    let dir = tempfile::tempdir().ok()?;
    let status = if file
        .path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("app"))
    {
        let plist = file.path.join("Contents/Info.plist");
        let output = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "CFBundleIconFile", "raw", "-o", "-"])
            .arg(plist)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let name = String::from_utf8(output.stdout).ok()?;
        let leaf = Path::new(name.trim()).file_name()?;
        let mut icon = file.path.join("Contents/Resources").join(leaf);
        if icon.extension().is_none() {
            icon.set_extension("icns");
        }
        std::process::Command::new("/usr/bin/sips")
            .args(["-Z", "128", "-s", "format", "png"])
            .arg(icon)
            .arg("--out")
            .arg(dir.path().join("icon.png"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?
    } else {
        std::process::Command::new("/usr/bin/qlmanage")
            .args(["-t", "-s", "400", "-o"])
            .arg(dir.path())
            .arg(&file.path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?
    };
    let value = if status.success() {
        std::fs::read_dir(dir.path()).ok()?.flatten().find_map(|p| {
            std::fs::read(p.path())
                .ok()
                .and_then(|v| gui::ImageSource::from_png(&v))
        })
    } else {
        None
    };
    let mut guard = cache.lock().ok()?;
    if guard.len() >= 48 {
        guard.pop_front();
    }
    guard.push_back((key, value.clone()));
    value
}

pub(super) fn picture(r: &Record, w: f32, h: f32, inspect: bool) -> Element {
    let kind = category(r);
    let source: Signal<Option<gui::ImageSource>> = Signal::new(None);
    #[cfg(test)]
    let fixture = r.path.starts_with("/Users/sample");
    #[cfg(not(test))]
    let fixture = false;
    #[cfg(test)]
    if fixture && matches!(r.kind, 0 | 4) {
        let name = filename(&r.path);
        let data: &[u8] = if name.contains("Lavender") {
            include_bytes!("../../../tests/fixtures/visual/lavender.png")
        } else if name.contains("Buddy") {
            include_bytes!("../../../tests/fixtures/visual/portrait.png")
        } else if name.contains("Sunrise") {
            include_bytes!("../../../tests/fixtures/visual/sunrise.png")
        } else if name.contains("Lake Hike") {
            include_bytes!("../../../tests/fixtures/visual/lake.png")
        } else if name.contains("City Time") {
            include_bytes!("../../../tests/fixtures/visual/city.png")
        } else if r.kind == 4 {
            include_bytes!("../../../tests/fixtures/visual/alpine.png")
        } else if name.contains("Trip") || name.contains("Coastline") {
            include_bytes!("../../../tests/fixtures/visual/coast.png")
        } else {
            include_bytes!("../../../tests/fixtures/visual/sunset.png")
        };
        source.set(gui::ImageSource::from_png(data));
    }
    #[cfg(target_os = "macos")]
    if !fixture
        && (matches!(r.kind, 0 | 4)
            || r.path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("app")))
    {
        let file = r.clone();
        gui::spawn(
            move |cancel| thumbnail(&file, cancel),
            move |result| source.set(result),
        );
    }
    let _ = fixture;
    let app = r
        .path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("app"));
    let name = filename(&r.path);
    let abbrev: String = name
        .trim_end_matches(".app")
        .split_whitespace()
        .filter_map(|p| p.chars().next())
        .take(2)
        .collect();
    let hue = [0x395cad, 0x356c87, 0x4d6d44, 0x775aa5, 0x8d643b][name.len() % 5];
    flex_row()
        .width(w.max(20.))
        .height(h)
        .flex_shrink(0.)
        .radius(if inspect { 11. } else { 5. })
        .justify_content(Justify::Center)
        .overflow(Overflow::Hidden)
        .background_image(dashboard::surface(
            if app { hue } else { 0x393850 },
            0x252c42,
        ))
        .child(dynamic_view(
            move || source.with(Option::is_some),
            move |_| {
                if let Some(image) = source.get_untracked() {
                    let (iw, ih) = image.size();
                    let scale = (w / iw.max(1) as f32).max(h / ih.max(1) as f32);
                    let dw = iw as f32 * scale;
                    let dh = ih as f32 * scale;
                    gui::image(image)
                        .position(Position::Absolute)
                        .left((w - dw) / 2.)
                        .top((h - dh) / 2.)
                        .width(dw)
                        .height(dh)
                        .into_element()
                } else if app {
                    title(&abbrev, if w > 40. { 23. } else { 12. }).into_element()
                } else {
                    appearance::file_icon(kind, if inspect { 58. } else { 23. })
                }
            },
        ))
        .into_element()
}

pub(super) fn metadata(record: &Record) -> Element {
    if !matches!(record.kind, 0 | 4) {
        return div().into_element();
    }
    let values = Signal::new(Vec::<(String, String)>::new());
    let path = record.path.clone();
    let video = record.kind == 0;
    #[cfg(target_os = "macos")]
    {
        #[cfg(test)]
        let sample = path.starts_with("/Users/sample");
        #[cfg(not(test))]
        let sample = false;
        if sample {
            let mut v = vec![("Dimensions".into(), "3840 × 2160".into())];
            if video {
                v.push(("Duration".into(), "18:24".into()))
            }
            values.set(v);
        } else {
            gui::spawn(
                move |_| {
                    let Ok(out) = std::process::Command::new("/usr/bin/mdls")
                        .args([
                            "-name",
                            "kMDItemPixelWidth",
                            "-name",
                            "kMDItemPixelHeight",
                            "-name",
                            "kMDItemDurationSeconds",
                        ])
                        .arg(path)
                        .output()
                    else {
                        return vec![];
                    };
                    if !out.status.success() {
                        return vec![];
                    }
                    let text = String::from_utf8_lossy(&out.stdout);
                    let number = |name: &str| {
                        text.lines()
                            .filter_map(|line| line.split_once('='))
                            .find(|(key, _)| key.trim() == name)
                            .and_then(|(_, v)| v.trim().parse::<f64>().ok())
                            .filter(|n| n.is_finite() && *n > 0.)
                    };
                    let mut v = vec![];
                    if let (Some(w), Some(h)) =
                        (number("kMDItemPixelWidth"), number("kMDItemPixelHeight"))
                    {
                        v.push(("Dimensions".into(), format!("{w:.0} × {h:.0}")))
                    }
                    if let Some(s) = number("kMDItemDurationSeconds") {
                        let s = s.round() as u64;
                        v.push(("Duration".into(), format!("{}:{:02}", s / 60, s % 60)))
                    }
                    v
                },
                move |out| values.set(out),
            );
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (path, video);
    dynamic_view(
        move || values.get(),
        move |rows| flex_column().children(rows.iter().map(|(k, v)| meta(k, v))),
    )
    .into_element()
}
