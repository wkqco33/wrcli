use super::{Align, Color, Style, display_width, stdout_is_styled};

/// A horizontal rule with an optional title.
///
/// # Example
///
/// ```
/// use wrcli::style::{Rule, Style, Color};
///
/// let rendered = Rule::new()
///     .title("Configuration")
///     .style(Style::new().fg(Color::Yellow))
///     .width(60)
///     .render(false);
///
/// assert!(rendered.contains("Configuration"));
/// ```
pub struct Rule {
    title: Option<String>,
    style: Style,
    title_style: Style,
    width: usize,
    line_char: char,
    align: Align,
}

impl Rule {
    /// Creates a new Rule with the default settings (80 columns, `─` character).
    pub fn new() -> Self {
        Rule {
            title: None,
            style: Style::new().fg(Color::BrightBlack),
            title_style: Style::new(),
            width: 80,
            line_char: '─',
            align: Align::Center,
        }
    }

    pub fn title(mut self, t: &str) -> Self {
        self.title = Some(t.to_owned());
        self
    }

    pub fn style(mut self, s: Style) -> Self {
        self.style = s;
        self
    }

    pub fn title_style(mut self, s: Style) -> Self {
        self.title_style = s;
        self
    }

    pub fn width(mut self, w: usize) -> Self {
        self.width = w;
        self
    }

    pub fn line_char(mut self, c: char) -> Self {
        self.line_char = c;
        self
    }

    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }

    /// Prints, auto-detecting whether stdout is a TTY.
    pub fn print(&self) {
        println!("{}", self.render(stdout_is_styled()));
    }

    /// Renders the rule as a `String`.
    pub fn render(&self, styled: bool) -> String {
        if let Some(ref title) = self.title {
            let title_part = format!(" {} ", title);
            let remaining = self.width.saturating_sub(display_width(&title_part));
            let (left, right) = match self.align {
                Align::Center => {
                    let left = remaining / 2;
                    let right = remaining - left;
                    (left, right)
                }
                Align::Left => {
                    let left = 2.min(remaining);
                    let right = remaining - left;
                    (left, right)
                }
                Align::Right => {
                    let right = 2.min(remaining);
                    let left = remaining - right;
                    (left, right)
                }
            };
            format!(
                "{}{}{}",
                self.style.apply(&fill_line(self.line_char, left), styled),
                self.title_style.apply(&title_part, styled),
                self.style.apply(&fill_line(self.line_char, right), styled),
            )
        } else {
            self.style
                .apply(&fill_line(self.line_char, self.width), styled)
        }
    }
}

/// Repeats `ch` to fill exactly `columns` display columns (pads with spaces for odd widths).
fn fill_line(ch: char, columns: usize) -> String {
    let cw = display_width(&ch.to_string()).max(1);
    let count = columns / cw;
    let rem = columns - count * cw;
    let mut out = ch.to_string().repeat(count);
    out.push_str(&" ".repeat(rem));
    out
}

impl Default for Rule {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_line() {
        let out = Rule::new().width(10).render(false);
        assert_eq!(out, "─".repeat(10));
    }

    #[test]
    fn with_title() {
        let out = Rule::new().title("Hello").width(20).render(false);
        assert!(out.contains("Hello"));
        assert!(out.contains('─'));
    }

    #[test]
    fn title_centered() {
        let out = Rule::new().title("X").width(11).render(false);
        // " X " is 3 chars; 11 - 3 = 8 → 4 on the left, 4 on the right
        let expected = format!("{} X {}", "─".repeat(4), "─".repeat(4));
        assert_eq!(out, expected);
    }

    #[test]
    fn custom_char() {
        let out = Rule::new().line_char('=').width(5).render(false);
        assert_eq!(out, "=====");
    }

    #[test]
    fn ansi_codes_when_styled() {
        let out = Rule::new()
            .style(Style::new().fg(Color::Red))
            .width(5)
            .render(true);
        assert!(out.contains("\x1b["));
    }
}
