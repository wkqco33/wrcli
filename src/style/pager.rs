//! Paged output via `PAGER`.
//!
//! clig.dev: "Use a pager (e.g. `less`) if you are outputting a lot of text...
//! Use a pager only if `stdin` or `stdout` is an interactive terminal."
//!
//! On a non-TTY (pipe/CI), it does not launch a pager and prints the text as is.

use crate::error::Result;
use std::io::Write;

const DEFAULT_PAGER: &str = "less -FIRX";

/// If stdout is a TTY, uses `PAGER` (default `less -FIRX`); otherwise prints as is.
///
/// An empty or whitespace-only `PAGER` falls back to the default. If launching the pager
/// fails (or the pager exits non-zero without reading), silently falls back to plain output.
pub fn page(text: &str) -> Result<()> {
    if !super::stdout_is_terminal() {
        print!("{}", text);
        return Ok(());
    }
    let pager = resolve_pager(std::env::var("PAGER").ok());
    if matches!(run_pager(&pager, text), PagerOutcome::Failed) {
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
    /// The pager closed stdin early (e.g. the user quit with `q`); do not re-dump the text.
    ClosedEarly,
    /// The pager could not be launched or exited with an error; caller falls back to plain output.
    Failed,
}

/// Spawns a pager process and feeds it the text.
///
/// Runs via `sh -c`, so values containing arguments like `PAGER="less -R"` also work.
fn run_pager(pager: &str, text: &str) -> PagerOutcome {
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
    match child.wait() {
        Ok(status) if status.success() => PagerOutcome::Displayed,
        _ => PagerOutcome::Failed,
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
        assert_eq!(run_pager("exit 1", "hello"), PagerOutcome::Failed);
    }

    #[test]
    fn successful_pager_is_reported_as_displayed() {
        assert_eq!(
            run_pager("cat >/dev/null", "hello"),
            PagerOutcome::Displayed
        );
    }
}
