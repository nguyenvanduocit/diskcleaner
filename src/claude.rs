//! Claude Code as a second opinion on what the rules found.
//!
//! When the `claude` CLI is installed, recent enough and logged in, the scan's items are handed to it (through
//! [claude-code-agent](https://github.com/nguyenvanduocit/claude-code-agent)) to classify, and it may name more places
//! worth a look. The rules stay in charge: Claude's word can make an item more cautious (an auto-ticked item it says
//! to keep is unticked) but never less, and a place it suggests passes the same checks as any removal target, is
//! measured here, offered as "Check First" and never ticked.
//!
//! The session gets read-only tools (Read, Glob, Grep) and none of the user's settings, hooks, plugins or MCP
//! servers; nothing of it is saved. `DISKCLEANER_CLAUDE=off` turns it off; `DISKCLEANER_CLAUDE_MODEL` picks the model.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use claude_code_agent::protocol::{Effort, PermissionMode};
use claude_code_agent::session::MIN_CLI_VERSION;
use claude_code_agent::{Agent, AgentEvent, Initialize, Session, SessionError, SessionOptions};
use serde::Deserialize;
use tokio_stream::StreamExt;

use crate::format::bytes;
use crate::{Item, Removal, Risk, catalog, clean, command, scan};

/// The model asked unless `DISKCLEANER_CLAUDE_MODEL` names another.
const MODEL: &str = "sonnet";
/// The largest items listed for Claude; the rest are left to the rules.
const LISTED: usize = 150;
/// Places Claude may suggest, at most.
const SUGGESTIONS: usize = 8;
/// A suggested place smaller than this is not offered.
const WORTH_SUGGESTING: u64 = 20 * 1024 * 1024;
/// Agentic turns a review may take.
const MAX_TURNS: u32 = 25;
/// How long a review may take in all.
const LIMIT: Duration = Duration::from_secs(5 * 60);
/// How long `claude --version` and `claude auth status` may take.
const CHECK: Duration = Duration::from_secs(20);

/// Places under home Claude may never suggest: the user's own files and what holds accounts, mail and keys.
const PRIVATE: &[&str] = &[
    "Documents",
    "Desktop",
    "Pictures",
    "Movies",
    "Music",
    "Library/Mail",
    "Library/Messages",
    "Library/Keychains",
    "Library/Mobile Documents",
    "Library/Photos",
    "Library/Safari",
    "Library/Cookies",
    "Library/Accounts",
    "Library/Calendars",
    "Library/Application Support/AddressBook",
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".config",
    ".password-store",
    ".claude",
];

/// Where Claude Code stands on this machine, and what it is doing for the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not looked for yet.
    Unknown,
    /// Turned off with `DISKCLEANER_CLAUDE=off`.
    Off,
    Checking,
    /// No `claude` executable.
    Missing,
    /// Installed, but older than the SDK needs.
    Outdated(String),
    /// Installed, not logged in.
    LoggedOut,
    /// Installed, but it does not run as expected.
    Broken(String),
    /// Reviewing the scan, with its version.
    Thinking(String),
    /// The review did not finish.
    Failed(String),
    /// The review is in: notes and suggestions given.
    Done { notes: usize, suggested: usize },
}

impl Status {
    /// A line for the window.
    #[must_use]
    pub fn line(&self) -> String {
        match self {
            Self::Unknown | Self::Off => String::new(),
            Self::Checking => "Looking for Claude Code…".to_owned(),
            Self::Missing => "Claude Code not installed".to_owned(),
            Self::Outdated(version) => format!("Claude Code {version} is too old (needs {MIN_CLI_VERSION})"),
            Self::LoggedOut => "Claude Code: run `claude` to log in".to_owned(),
            Self::Broken(why) => format!("Claude Code does not run: {why}"),
            Self::Thinking(_) => "Claude is reviewing…".to_owned(),
            Self::Failed(why) => format!("Claude review failed: {why}"),
            Self::Done { notes, suggested } => format!("Claude reviewed {notes} · {suggested} suggested"),
        }
    }

    /// Whether Claude is still at work.
    #[must_use]
    pub const fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Thinking(_))
    }
}

/// The CLI on this machine, checked to run and be logged in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claude {
    pub binary: PathBuf,
    pub version: String,
    /// `PATH` for it: an app opened from Finder has none worth the name, and an npm-installed CLI needs `node`.
    env: Vec<(String, String)>,
}

/// What Claude made of one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Safe,
    Review,
    Keep,
}

impl Verdict {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Safe => "Claude: safe",
            Self::Review => "Claude: check",
            Self::Keep => "Claude: keep",
        }
    }
}

/// Claude's word on one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub verdict: Verdict,
    pub reason: String,
}

/// A finished review.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advice {
    /// By item id, for the items listed and the ones suggested.
    pub notes: HashMap<String, Note>,
    /// Places the rules did not find, checked and measured.
    pub suggested: Vec<Item>,
    /// A sentence or two for the user.
    pub summary: String,
    pub cost_usd: Option<f64>,
}

/// The `claude` executable, looked for where installers put it, then on `PATH`.
#[must_use]
pub fn binary(home: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "claude.exe" } else { "claude" };
    let mut places = vec![home.join(".local/bin").join(exe), home.join(".claude/local").join(exe)];
    #[cfg(unix)]
    places.extend(["/opt/homebrew/bin/claude", "/usr/local/bin/claude"].map(PathBuf::from));
    places.extend([home.join(".npm-global/bin").join(exe), home.join(".bun/bin").join(exe)]);
    if let Some(paths) = std::env::var_os("PATH") {
        places.extend(std::env::split_paths(&paths).filter(|p| p.is_absolute()).map(|p| p.join(exe)));
    }
    places.into_iter().find(|p| p.is_file())
}

/// `PATH` with the CLI's own folder and the usual tool folders first.
fn search_path(binary: &Path) -> String {
    let mut dirs: Vec<PathBuf> = binary.parent().map(Path::to_path_buf).into_iter().collect();
    #[cfg(unix)]
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
    if let Some(paths) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&paths));
    }
    let mut seen = Vec::new();
    dirs.retain(|d| !seen.contains(d) && {
        seen.push(d.clone());
        true
    });
    std::env::join_paths(dirs).map_or_else(|_| String::new(), |p| p.to_string_lossy().into_owned())
}

/// `a` is an older dotted version than `b`.
fn older(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split('.').map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
    };
    parts(a) < parts(b)
}

/// `loggedIn` of `claude auth status`'s JSON.
fn logged_in(json: &str) -> Option<bool> {
    serde_json::from_str::<serde_json::Value>(json).ok()?.get("loggedIn")?.as_bool()
}

fn failure(e: command::Failure) -> String {
    match e {
        command::Failure::Start(why) => why,
        command::Failure::Silent => "it did not answer".to_owned(),
        command::Failure::Said(said) => said.lines().last().unwrap_or("it exited with an error").to_owned(),
    }
}

/// Find Claude Code and check it runs and is logged in. Only for this user's own home folder, as with Docker: a
/// scan of another folder (a test's) never reaches the real CLI and its account.
///
/// # Errors
///
/// The [`Status`] to show when it cannot be used.
pub fn detect(home: &Path) -> Result<Claude, Status> {
    if std::env::var_os("DISKCLEANER_CLAUDE").is_some_and(|v| v == "off") || std::env::home_dir().as_deref() != Some(home)
    {
        return Err(Status::Off);
    }
    let binary = binary(home).ok_or(Status::Missing)?;
    let env = vec![("PATH".to_owned(), search_path(&binary))];
    let said = command::run(&binary, &["--version"], &env, CHECK).map_err(|e| Status::Broken(failure(e)))?;
    let version = said.split_whitespace().next().unwrap_or_default().to_owned();
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(Status::Broken(format!("unexpected version `{}`", said.trim())));
    }
    if older(&version, MIN_CLI_VERSION) {
        return Err(Status::Outdated(version));
    }
    let auth = command::output(&binary, &["auth", "status"], &env, CHECK).map_err(|e| Status::Broken(failure(e)))?;
    match logged_in(&auth.stdout) {
        Some(true) => {}
        Some(false) => return Err(Status::LoggedOut),
        None if !auth.success => return Err(Status::Broken(failure(command::Failure::Said(auth.stderr)))),
        // A format this app does not know: the session will tell.
        None => {}
    }
    Ok(Claude { binary, version, env })
}

/// An item as one line of the list Claude reads, numbered from 1.
fn line(number: usize, item: &Item, home: &Path, now: SystemTime) -> String {
    let place = if item.path.is_absolute() {
        item.path.strip_prefix(home).map_or_else(|_| item.path.display().to_string(), |rest| format!("~/{}", rest.display()))
    } else {
        format!("docker {}", item.path.display())
    };
    let modified = fs::symlink_metadata(&item.path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| now.duration_since(at).ok())
        .map_or_else(|| "-".to_owned(), |age| format!("{} days ago", age.as_secs() / 86_400));
    let rule = if item.risk == Risk::Safe { "safe" } else { "review" };
    format!("{number} | {} | {} | {place} | {} | {modified} | {rule}", item.group, item.name, bytes(item.size))
}

const SYSTEM: &str = "You advise a disk cleaning app on what is safe to delete. You never delete or change anything: \
you look, judge, and answer through the structured output. Be concrete and brief.";

fn prompt(listed: &[&Item], home: &Path) -> String {
    let now = SystemTime::now();
    let lines: Vec<String> = listed.iter().enumerate().map(|(n, item)| line(n + 1, item, home, now)).collect();
    format!(
        "Disk Cleaner scanned the home folder (`~` = {home}) with fixed rules. Each item below has the rules' risk: \
\"safe\" is a known rebuildable cache, \"review\" means the user should check first.

1. For every item, give a verdict and a reason (one short sentence, at most 15 words, specific to the item: which \
app or project owns it, whether it comes back by itself, what would be lost):
   - \"safe\": rebuildable or disposable; deleting costs only time or a download.
   - \"review\": may hold something the user wants; say what to check.
   - \"keep\": deleting would likely lose work, settings or data that is hard to get back.
2. Suggest at most {SUGGESTIONS} more places under `~` that the list does not cover (not inside a listed path and \
not containing one) and that are likely large and disposable, such as caches of tools you can see installed. Give \
each as a `~/` path you confirmed exists with Glob, a short name, and a reason. Never suggest a top-level folder of \
`~`, the user's documents, photos, mail, keys, or a whole app's data folder.
3. Write a summary of one or two sentences: where the space is and what to clean first.

You may use Glob, Grep and Read to look around, for example to see what a project is or whether the app owning some \
data is still in /Applications. Keep it short: about 15 tool calls at most.

Items (id | group | name | path | size | last modified | rule):
{}",
        lines.join("\n"),
        home = home.display(),
    )
}

fn schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "The item's id from the list" },
                        "verdict": { "type": "string", "enum": ["safe", "review", "keep"] },
                        "reason": { "type": "string" }
                    },
                    "required": ["id", "verdict", "reason"]
                }
            },
            "suggestions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "A path starting with ~/" },
                        "name": { "type": "string" },
                        "reason": { "type": "string" }
                    },
                    "required": ["path", "name", "reason"]
                }
            },
            "summary": { "type": "string" }
        },
        "required": ["items", "suggestions", "summary"]
    })
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    items: Vec<AnswerItem>,
    #[serde(default)]
    suggestions: Vec<Suggestion>,
    #[serde(default)]
    summary: String,
}

#[derive(Deserialize)]
struct AnswerItem {
    id: serde_json::Value,
    verdict: Verdict,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
struct Suggestion {
    path: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    reason: String,
}

/// At most `limit` characters of `text`, on one line.
fn short(text: &str, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= limit {
        return text;
    }
    let mut cut: String = text.chars().take(limit.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// Ask Claude about `items` (largest first), then check and measure what it suggests. `stop` is asked as it goes.
///
/// # Errors
///
/// Why there is no review: the CLI failed, the answer was not understood, or `stop` said so.
pub fn review(claude: &Claude, items: &[Item], home: &Path, stop: &dyn Fn() -> bool) -> Result<Advice, String> {
    let listed: Vec<&Item> = items.iter().take(LISTED).collect();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let (value, cost_usd) = runtime.block_on(converse(claude, home, prompt(&listed, home), stop))?;
    let answer: Answer = serde_json::from_value(value).map_err(|e| format!("unexpected answer: {e}"))?;
    let mut notes = notes_by_id(answer.items, &listed);
    let mut suggested = Vec::new();
    let mut taken: Vec<PathBuf> =
        items.iter().filter(|i| i.path.is_absolute()).filter_map(|i| fs::canonicalize(&i.path).ok()).collect();
    for suggestion in answer.suggestions.into_iter().take(SUGGESTIONS) {
        if stop() {
            return Err("cancelled".to_owned());
        }
        let Some((path, real)) = admissible(&suggestion.path, home, &taken) else {
            continue;
        };
        let size = scan::disk_usage(&path, stop);
        if size < WORTH_SUGGESTING {
            continue;
        }
        let id = path.display().to_string();
        let name = short(if suggestion.name.trim().is_empty() { &suggestion.path } else { &suggestion.name }, 60);
        notes.insert(id.clone(), Note { verdict: Verdict::Review, reason: short(&suggestion.reason, 140) });
        suggested.push(Item {
            id,
            group: catalog::SUGGESTED,
            name,
            path,
            size,
            risk: Risk::Review,
            removal: Removal::Whole,
        });
        taken.push(real);
    }
    Ok(Advice { notes, suggested, summary: short(&answer.summary, 400), cost_usd })
}

/// Claude's notes by item id; `listed` is numbered from 1, and a number not on it is dropped.
fn notes_by_id(answers: Vec<AnswerItem>, listed: &[&Item]) -> HashMap<String, Note> {
    answers
        .into_iter()
        .filter_map(|a| {
            let number = match &a.id {
                serde_json::Value::String(s) => s.trim().parse::<usize>().ok()?,
                serde_json::Value::Number(n) => usize::try_from(n.as_u64()?).ok()?,
                _ => return None,
            };
            let item = listed.get(number.checked_sub(1)?)?;
            Some((item.id.clone(), Note { verdict: a.verdict, reason: short(&a.reason, 140) }))
        })
        .collect()
}

/// The suggested `text` as a path, and its real form, when it may be offered: under `home`, at least two levels
/// down, not a link, not private, not a repository, removable by [`clean::refusal`]'s rules, and apart from every
/// path in `taken`.
fn admissible(text: &str, home: &Path, taken: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    let text = text.trim();
    let path = match text.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if Path::new(text).is_absolute() => PathBuf::from(text),
        None => return None,
    };
    if path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return None;
    }
    let meta = fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() || clean::refusal(&path, home).is_some() {
        return None;
    }
    let real = fs::canonicalize(&path).ok()?;
    let rest = real.strip_prefix(fs::canonicalize(home).ok()?).ok()?;
    if rest.components().count() < 2 || PRIVATE.iter().any(|p| rest.starts_with(p)) {
        return None;
    }
    if rest.components().any(|c| catalog::NEVER.iter().any(|n| c.as_os_str().to_string_lossy().contains(n))) {
        return None;
    }
    if meta.is_dir() && real.join(".git").exists() {
        return None;
    }
    if taken.iter().any(|t| real.starts_with(t) || t.starts_with(&real)) {
        return None;
    }
    Some((path, real))
}

async fn converse(
    claude: &Claude,
    home: &Path,
    prompt: String,
    stop: &dyn Fn() -> bool,
) -> Result<(serde_json::Value, Option<f64>), String> {
    let tools: Vec<String> = ["Read", "Glob", "Grep"].map(String::from).to_vec();
    let opts = SessionOptions {
        binary: claude.binary.clone(),
        cwd: Some(home.to_path_buf()),
        model: Some(std::env::var("DISKCLEANER_CLAUDE_MODEL").unwrap_or_else(|_| MODEL.to_owned())),
        effort: Some(Effort::Low),
        permission_mode: Some(PermissionMode::DontAsk),
        max_turns: Some(MAX_TURNS),
        tools: Some(tools.clone()),
        allowed_tools: tools,
        add_dirs: if cfg!(target_os = "macos") { vec![PathBuf::from("/Applications")] } else { Vec::new() },
        persist_session: false,
        setting_sources: Some(Vec::new()),
        strict_mcp_config: true,
        env: claude.env.clone(),
        ..Default::default()
    };
    let init = Initialize {
        json_schema: Some(schema()),
        append_system_prompt: Some(SYSTEM.to_owned()),
        title: Some("Disk Cleaner review".to_owned()),
        ..Default::default()
    };
    let session = Session::spawn(opts, init).await.map_err(|e| match e {
        SessionError::UnsupportedCliVersion { found, .. } => format!("Claude Code {found} is too old"),
        e => e.to_string(),
    })?;
    let answer = async {
        let mut stream = Agent::new(session.clone()).prompt(prompt).await.map_err(|e| e.to_string())?;
        let started = Instant::now();
        loop {
            if stop() {
                return Err("cancelled".to_owned());
            }
            if started.elapsed() > LIMIT {
                return Err("it took too long".to_owned());
            }
            match tokio::time::timeout(Duration::from_millis(250), stream.next()).await {
                Err(_) => {}
                Ok(None) => return Err("it ended without an answer".to_owned()),
                Ok(Some(AgentEvent::Done(result))) => {
                    return result
                        .structured_output
                        .map(|value| (value, result.total_cost_usd))
                        .ok_or_else(|| "it gave no structured answer".to_owned());
                }
                Ok(Some(AgentEvent::Error(error))) => return Err(error.message),
                Ok(Some(_)) => {}
            }
        }
    }
    .await;
    session.close().await;
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(older("2.1.99", "2.1.329"));
        assert!(!older("2.1.337", "2.1.329"));
        assert!(!older("2.1.329", "2.1.329"));
        assert!(older("1.9.999", "2.0.0"));
    }

    #[test]
    fn auth_status_is_read() {
        assert_eq!(logged_in(r#"{"loggedIn": true, "authMethod": "claude.ai"}"#), Some(true));
        assert_eq!(logged_in(r#"{"loggedIn": false}"#), Some(false));
        assert_eq!(logged_in("Not logged in"), None);
    }

    #[test]
    fn reasons_are_one_short_line() {
        assert_eq!(short("  two\n lines ", 20), "two lines");
        assert_eq!(short("abcdefghij", 5), "abcd…");
    }

    #[test]
    fn suggestions_are_held_to_safe_places() {
        let home = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp/claude-home"));
        fs::remove_dir_all(home).ok();
        for dir in [".cache/tool/blobs", "Documents/old", "work/repo/.git", "work/listed/inner", ".ssh/keys"] {
            fs::create_dir_all(home.join(dir)).unwrap();
        }
        let home = fs::canonicalize(home).unwrap();
        let taken = vec![home.join("work/listed")];
        let ok = |text: &str| admissible(text, &home, &taken).map(|(path, _)| path);
        assert_eq!(ok("~/.cache/tool"), Some(home.join(".cache/tool")));
        assert_eq!(ok(&home.join(".cache/tool/blobs").display().to_string()), Some(home.join(".cache/tool/blobs")));
        assert_eq!(ok("~/.cache"), None, "a top-level folder");
        assert_eq!(ok("~/Documents/old"), None, "the user's documents");
        assert_eq!(ok("~/.ssh/keys"), None, "keys");
        assert_eq!(ok("~/work/repo"), None, "a repository");
        assert_eq!(ok("~/work/listed/inner"), None, "inside a listed item");
        assert_eq!(ok("~/work"), None, "holds a listed item");
        assert_eq!(ok("~/.cache/../work/x"), None);
        assert_eq!(ok("~/.cache/missing"), None);
        assert_eq!(ok(".cache/tool"), None, "relative");
        assert_eq!(ok("/tmp/elsewhere"), None, "outside home");
    }

    #[test]
    fn answers_map_back_to_items() {
        let item = |n: u64| Item {
            id: format!("/x/{n}"),
            group: catalog::DEV,
            name: format!("n{n}"),
            path: PathBuf::from(format!("/x/{n}")),
            size: n,
            risk: Risk::Safe,
            removal: Removal::Whole,
        };
        let items = [item(1), item(2)];
        let listed: Vec<&Item> = items.iter().collect();
        let text = prompt(&listed, Path::new("/home/u"));
        assert!(text.contains("1 | Developer | n1 | /x/1 | 1 B | - | safe"), "{text}");
        let answer: Answer = serde_json::from_value(serde_json::json!({
            "items": [
                { "id": "2", "verdict": "keep", "reason": "r" },
                { "id": 1, "verdict": "safe", "reason": "s" },
                { "id": "9", "verdict": "safe", "reason": "not listed" }
            ],
            "suggestions": [],
            "summary": "x"
        }))
        .unwrap();
        let got = notes_by_id(answer.items, &listed);
        assert_eq!(got.len(), 2);
        assert_eq!(got["/x/2"], Note { verdict: Verdict::Keep, reason: "r".to_owned() });
        assert_eq!(got["/x/1"].verdict, Verdict::Safe);
    }
}
