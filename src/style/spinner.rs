use super::{Color, Style, stdout_is_styled, stdout_is_terminal};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

const DEFAULT_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// A terminal spinner for long-running operations.
///
/// Follows clig.dev animation rules: animated via `\r` when connected to a TTY,
/// but suppresses animations in non-TTY environments (pipes and CI).
///
/// # Example
///
/// ```
/// use wrcli::style::Spinner;
///
/// let mut sp = Spinner::new("Downloading assets...");
/// sp.step();
/// ```
pub struct Spinner {
    message: String,
    frame: usize,
    frames: &'static [&'static str],
    style: Style,
    message_style: Style,
    finished: AtomicBool,
}

impl Spinner {
    pub fn new(message: &str) -> Self {
        Spinner {
            message: message.to_owned(),
            frame: 0,
            frames: DEFAULT_FRAMES,
            style: Style::new().fg(Color::Cyan).bold(),
            message_style: Style::new(),
            finished: AtomicBool::new(false),
        }
    }

    /// Sets custom frames for the spinner animation.
    pub fn frames(mut self, frames: &'static [&'static str]) -> Self {
        self.frames = frames;
        self
    }

    /// Sets the spinner symbol style.
    pub fn style(mut self, s: Style) -> Self {
        self.style = s;
        self
    }

    /// Sets the message style.
    pub fn message_style(mut self, s: Style) -> Self {
        self.message_style = s;
        self
    }

    /// Updates the message text.
    pub fn set_message(&mut self, msg: &str) {
        self.message = msg.to_owned();
    }

    /// Advances the frame counter without printing.
    pub fn step(&mut self) {
        if !self.frames.is_empty() {
            self.frame = (self.frame + 1) % self.frames.len();
        }
    }

    /// Renders the spinner string for the current frame.
    pub fn render(&self, styled: bool) -> String {
        let sym = if self.frames.is_empty() {
            ""
        } else {
            self.frames[self.frame % self.frames.len()]
        };
        let sym_styled = self.style.apply(sym, styled);
        let msg_styled = self.message_style.apply(&self.message, styled);
        format!("{} {}", sym_styled, msg_styled)
    }

    /// Advances the spinner and writes to stdout if connected to a TTY.
    pub fn tick(&mut self) {
        self.step();
        if stdout_is_terminal() {
            print!("\r{}", self.render(stdout_is_styled()));
            let _ = std::io::stdout().flush();
        }
    }

    /// Finishes the spinner. On a TTY clears/ends the line, otherwise prints nothing extra.
    /// Repeated calls (including after `finish_with_message`) are ignored.
    pub fn finish(&self) {
        if let Some(out) = self.finish_output(stdout_is_terminal()) {
            print!("{out}");
        }
    }

    /// Finishes the spinner and prints a final completion message. Repeated calls are ignored.
    pub fn finish_with_message(&self, msg: &str) {
        if let Some(out) = self.finish_message_output(msg, stdout_is_terminal()) {
            print!("{out}");
        }
    }

    fn finish_output(&self, is_tty: bool) -> Option<String> {
        if self.finished.swap(true, Ordering::SeqCst) {
            return None;
        }
        is_tty.then(|| "\n".to_owned())
    }

    fn finish_message_output(&self, msg: &str, is_tty: bool) -> Option<String> {
        if self.finished.swap(true, Ordering::SeqCst) {
            return None;
        }
        Some(if is_tty {
            format!("\r{msg}\n")
        } else {
            format!("{msg}\n")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_is_idempotent() {
        let s = Spinner::new("Working");
        assert_eq!(s.finish_output(true), Some("\n".to_owned()));
        assert_eq!(s.finish_output(true), None);
        assert_eq!(s.finish_message_output("Done", true), None);
    }

    #[test]
    fn finish_with_message_is_idempotent() {
        let s = Spinner::new("Working");
        assert_eq!(
            s.finish_message_output("Done", false),
            Some("Done\n".to_owned())
        );
        assert_eq!(s.finish_message_output("Done", false), None);
        assert_eq!(s.finish_output(true), None);
    }
}
