//! Running another program with a time limit, so a stuck one cannot hold a job.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Why a run gave no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It could not be started.
    Start(String),
    /// It did not finish within the limit, and was stopped.
    Silent,
    /// It exited unsuccessfully, saying this on stderr.
    Said(String),
}

/// What a finished program said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Run `program args` with `env` added, stopping it after `limit`.
///
/// # Errors
///
/// It could not be started or did not finish in time.
pub fn output(program: &Path, args: &[&str], env: &[(String, String)], limit: Duration) -> Result<Output, Failure> {
    let mut child = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Failure::Start(e.to_string()))?;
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
        match child.try_wait().map_err(|e| Failure::Start(e.to_string()))? {
            Some(status) => {
                return Ok(Output {
                    success: status.success(),
                    stdout: out.join().unwrap_or_default(),
                    stderr: err.join().unwrap_or_default(),
                });
            }
            None if started.elapsed() > limit => {
                child.kill().ok();
                child.wait().ok();
                return Err(Failure::Silent);
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// [`output`], keeping only a successful run's stdout.
///
/// # Errors
///
/// As [`output`], and [`Failure::Said`] with stderr when the program exits unsuccessfully.
pub fn run(program: &Path, args: &[&str], env: &[(String, String)], limit: Duration) -> Result<String, Failure> {
    let out = output(program, args, env, limit)?;
    if out.success { Ok(out.stdout) } else { Err(Failure::Said(out.stderr.trim().to_owned())) }
}
