//! Docker images no container uses, and the build cache. Removal goes through `docker` itself (`rmi` without
//! `--force`, so an image in use is refused); the VM's disk files are never touched.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The `docker` binary. An app opened from Finder has no shell `PATH`, so the usual places are looked in; the
/// system-wide ones only when `home` is this user's own, so a scan of another folder never reaches the real daemon.
#[must_use]
pub fn binary(home: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    if home.join(".orbstack/bin/docker").is_file() {
        return Some(home.join(".orbstack/bin/docker"));
    }
    if std::env::home_dir().as_deref() != Some(home) {
        return None;
    }
    #[cfg(target_os = "macos")]
    for path in ["/usr/local/bin/docker", "/opt/homebrew/bin/docker"] {
        if Path::new(path).is_file() {
            return Some(path.into());
        }
    }
    let executable = if cfg!(windows) { "docker.exe" } else { "docker" };
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(executable))
        .find(|path| path.is_file())
}

/// Run `docker args`, giving up after 20 s so a stuck daemon cannot hold the scan.
///
/// # Errors
///
/// What docker said, or that it did not answer.
pub fn run(docker: &Path, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new(docker)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Read while waiting: a full pipe would stop the child.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut out = String::new();
            if let Some(mut p) = pipe {
                p.read_to_string(&mut out).ok();
            }
            out
        })
    };
    let out = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let err = drain(child.stderr.take().map(|p| Box::new(p) as _));
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(out.join().unwrap_or_default()),
            Some(_) => return Err(err.join().unwrap_or_default().trim().to_owned()),
            None if started.elapsed() > Duration::from_secs(20) => {
                child.kill().ok();
                return Err("docker did not answer".to_owned());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// `2.23GB` as bytes: docker's decimal units. Anything after the unit is ignored.
#[must_use]
pub fn parse_size(s: &str) -> u64 {
    let s = s.split_whitespace().next().unwrap_or("");
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let scale: u64 = match s.get(digits.len()..).unwrap_or("") {
        "kB" | "KB" => 1_000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        "TB" => 1_000_000_000_000,
        _ => 1,
    };
    let (whole, frac) = digits.split_once('.').unwrap_or((&digits, ""));
    let whole = whole.parse::<u64>().unwrap_or(0).saturating_mul(scale);
    let mut part = scale;
    frac.chars().filter_map(|c| c.to_digit(10)).fold(whole, |sum, d| {
        part /= 10;
        sum.saturating_add(part.saturating_mul(u64::from(d)))
    })
}

/// An image no container uses.
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    pub id: String,
    pub name: String,
    pub size: u64,
}

/// Lines of `id \t repository \t tag \t size`, without the ids in `used`.
#[must_use]
pub fn unused(listing: &str, used: &BTreeSet<&str>) -> Vec<Image> {
    // An image with several tags is listed once per tag.
    let mut seen = BTreeSet::new();
    listing
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            let (id, repo, tag, size) = (f.next()?, f.next()?, f.next()?, f.next()?);
            (!used.contains(id) && seen.insert(id.to_owned())).then(|| Image {
                id: id.to_owned(),
                name: match (repo, tag) {
                    ("<none>", _) => "untagged image".to_owned(),
                    (_, "<none>") => repo.to_owned(),
                    _ => format!("{repo}:{tag}"),
                },
                size: parse_size(size),
            })
        })
        .collect()
}

/// The unused images, as docker lists them now.
///
/// # Errors
///
/// As [`run`].
pub fn unused_images(docker: &Path) -> Result<Vec<Image>, String> {
    let containers = run(docker, &["ps", "-aq"])?;
    let ids: Vec<&str> = containers.split_whitespace().collect();
    let used = if ids.is_empty() {
        String::new()
    } else {
        let mut args = vec!["inspect", "--format", "{{.Image}}"];
        args.extend(ids);
        run(docker, &args)?
    };
    let listing = run(docker, &["images", "--no-trunc", "--format", "{{.ID}}\t{{.Repository}}\t{{.Tag}}\t{{.Size}}"])?;
    Ok(unused(&listing, &used.split_whitespace().collect()))
}

/// Bytes of build cache docker says it can give back.
#[must_use]
pub fn build_cache(docker: &Path) -> u64 {
    run(docker, &["system", "df", "--format", "{{.Type}}\t{{.Reclaimable}}"])
        .ok()
        .and_then(|out| out.lines().find_map(|l| l.strip_prefix("Build Cache\t").map(parse_size)))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_decimal() {
        assert_eq!(parse_size("2.23GB"), 2_230_000_000);
        assert_eq!(parse_size("28.6MB"), 28_600_000);
        assert_eq!(parse_size("4.341GB (48%)"), 4_341_000_000);
        assert_eq!(parse_size("0B"), 0);
    }

    #[test]
    fn an_image_a_container_uses_is_not_offered() {
        let listing = "sha256:a\trust\tlatest\t2GB\nsha256:b\tapp\tlatest\t1GB\nsha256:c\t<none>\t<none>\t5MB\n";
        let got = unused(listing, &BTreeSet::from(["sha256:b"]));
        let names: Vec<&str> = got.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["rust:latest", "untagged image"]);
    }
}
