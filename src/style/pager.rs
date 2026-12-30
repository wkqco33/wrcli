//! Paged output via `PAGER`.
//!
//! clig.dev: "Use a pager (e.g. `less`) if you are outputting a lot of text...
//! Use a pager only if `stdin` or `stdout` is an interactive terminal."
//!
//! On a non-TTY (pipe/CI), it does not launch a pager and prints the text as is.

use crate::error::Result;
use std::io::Write;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

const DEFAULT_PAGER: &str = "less -FIRX";
/// Wait polling slice while a pager is running.
const WAIT_POLL_SLICE: Duration = Duration::from_millis(5);

/// If stdout is a TTY, uses `PAGER` (default `less -FIRX`); otherwise prints as is.
///
/// An empty or whitespace-only `PAGER` falls back to the default. If launching the pager
/// fails (or the pager exits non-zero without reading), silently falls back to plain output.
pub fn page(text: &str) -> Result<()> {
    page_with_timeout(text, None)
}

/// Like [`page`], but kills the pager when it does not exit within `timeout` after the text
/// has been handed over to its stdin. A timeout never re-prints the text.
///
/// Note: the timeout covers waiting for the pager to exit; it does not bound writing a very
/// large body into a pager that never reads its stdin.
pub fn page_with_timeout(text: &str, timeout: Option<Duration>) -> Result<()> {
    if !super::stdout_is_terminal() {
        print!("{}", text);
        return Ok(());
    }
    let pager = resolve_pager(std::env::var("PAGER").ok());
    if matches!(run_pager(&pager, text, timeout), PagerOutcome::Failed) {
        print!("{}", text);
    }
    Ok(())
}

/// Resolves the pager command, treating an empty/whitespace `PAGER` as unset.
fn resolve_pager(var: Option<String>) -> String {
    match var {
        Some(v) if !v.trim().is_empty() => v,
        _ => DEFAULT_PAGER.to_owned(),
    }
}

/// Result of feeding text to a pager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PagerOutcome {
    /// The pager consumed the text and exited successfully.
    Displayed,
    /// The pager closed stdin early (e.g. the user quit with `q`) or was killed on timeout;
    /// do not re-dump the text.
    ClosedEarly,
    /// The pager could not be launched or exited with an error; caller falls back to plain output.
    Failed,
}

/// Spawns a pager process and feeds it the text.
///
/// Runs via `sh -c`, so values containing arguments like `PAGER="less -R"` also work.
fn run_pager(pager: &str, text: &str, timeout: Option<Duration>) -> PagerOutcome {
    let spawned = std::process::Command::new("sh")
        .arg("-c")
        .arg(pager)
        .stdin(std::process::Stdio::piped())
        .spawn();
    let Ok(mut child) = spawned else {
        return PagerOutcome::Failed;
    };
    if let Some(stdin) = child.stdin.as_mut()
        && stdin.write_all(text.as_bytes()).is_err()
    {
        let _ = child.wait();
        return PagerOutcome::ClosedEarly;
    }
    drop(child.stdin.take());
    match wait_with_timeout(&mut child, timeout) {
        WaitOutcome::Exited(status) if status.success() => PagerOutcome::Displayed,
        WaitOutcome::Exited(_) | WaitOutcome::Error => PagerOutcome::Failed,
        WaitOutcome::TimedOut => {
            let _ = child.kill();
            let _ = child.wait();
            log::debug!("pager timed out and was terminated");
            PagerOutcome::ClosedEarly
        }
    }
}

enum WaitOutcome {
    Exited(ExitStatus),
    TimedOut,
    Error,
}

fn wait_with_timeout(child: &mut std::process::Child, timeout: Option<Duration>) -> WaitOutcome {
    let Some(timeout) = timeout else {
        return match child.wait() {
            Ok(status) => WaitOutcome::Exited(status),
            Err(_) => WaitOutcome::Error,
        };
    };
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return WaitOutcome::Exited(status),
            Ok(None) => {}
            Err(_) => return WaitOutcome::Error,
        }
        if Instant::now() >= deadline {
            return WaitOutcome::TimedOut;
        }
        std::thread::sleep(WAIT_POLL_SLICE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_pager_env_falls_back_to_default() {
        assert_eq!(resolve_pager(Some(String::new())), DEFAULT_PAGER);
        assert_eq!(resolve_pager(Some("   ".to_owned())), DEFAULT_PAGER);
        assert_eq!(resolve_pager(None), DEFAULT_PAGER);
        assert_eq!(resolve_pager(Some("less -R".to_owned())), "less -R");
    }

    #[test]
    fn failing_pager_is_reported_as_failed() {
        assert_eq!(
            run_pager("cat >/dev/null; exit 1", "hello", None),
            PagerOutcome::Failed
        );
    }

    #[test]
    fn successful_pager_is_reported_as_displayed() {
        assert_eq!(
            run_pager("cat >/dev/null", "hello", None),
            PagerOutcome::Displayed
        );
    }

    #[test]
    fn timeout_kills_a_hanging_pager() {
        let start = Instant::now();
        let outcome = run_pager("sleep 5", "hello", Some(Duration::from_millis(80)));
        assert_eq!(outcome, PagerOutcome::ClosedEarly);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "timeout did not bound wait: {:?}",
            start.elapsed()
        );
    }
}
