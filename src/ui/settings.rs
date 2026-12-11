//! Scan preferences stored between launches. CLI options override saved defaults.
use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Preferences {
    pub folder: PathBuf,
    pub deep: bool,
    pub scheduled: bool,
    pub weekly: bool,
}

fn config_file() -> io::Result<PathBuf> {
    #[cfg(target_os = "macos")]
    let dir = std::env::home_dir().map(|p| p.join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let dir = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".config")));
    Ok(dir
        .ok_or_else(|| io::Error::other("Missing settings directory"))?
        .join("Disk Scout/settings.json"))
}

impl Preferences {
    pub fn current(state: State) -> Self {
        Self {
            folder: state.dirs.with_untracked(|p| p.1.clone()),
            deep: state.deep.get_untracked(),
            scheduled: state.scheduled.get_untracked(),
            weekly: state.weekly.get_untracked(),
        }
    }

    fn apply(&self, state: State) {
        state.dirs.update(|dirs| dirs.1 = self.folder.clone());
        state.deep.set(self.deep);
        state.scheduled.set(self.scheduled);
        state.weekly.set(self.weekly);
    }

    pub fn save(&self, state: State) -> io::Result<()> {
        if !self.folder.is_absolute() || !self.folder.is_dir() {
            return Err(io::Error::other(
                "Choose an existing folder using its full path.",
            ));
        }
        self.write(&config_file()?)?;
        self.apply(state);
        Ok(())
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("Missing settings directory"))?;
        fs::create_dir_all(dir)?;
        let file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(file.as_file(), self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}

impl State {
    #[must_use]
    pub fn from_preferences() -> Self {
        let state = Self::new();
        let loaded = config_file()
            .and_then(fs::read)
            .and_then(|b| Ok(serde_json::from_slice::<Preferences>(&b)?));
        match loaded {
            Ok(mut prefs) => {
                if std::env::args_os().any(|v| v == "--root") {
                    prefs.folder = state.dirs.get_untracked().1;
                }
                prefs.deep |= state.deep.get_untracked();
                prefs.apply(state);
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                state.message.set(format!("Could not load settings: {e}"))
            }
            _ => {}
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_preferences_round_trip_and_can_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config/settings.json");
        let mut prefs = Preferences {
            folder: dir.path().into(),
            deep: true,
            scheduled: true,
            weekly: false,
        };
        prefs.write(&path).unwrap();
        prefs.weekly = true;
        prefs.write(&path).unwrap();
        assert_eq!(
            serde_json::from_slice::<Preferences>(&fs::read(path).unwrap()).unwrap(),
            prefs
        );
    }
}
