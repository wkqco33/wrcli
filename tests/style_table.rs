use wrcli::style::{Align, BoxStyle, Color, Style, Table, display_width};

#[test]
fn table_custom_box_style_rounded() {
    let out = Table::new()
        .box_style(BoxStyle::Rounded)
        .headers(["Name", "Age"])
        .row(["Alice", "30"])
        .render(false);
    assert!(out.contains('╭'));
    assert!(out.contains('╮'));
    assert!(out.contains('╰'));
    assert!(out.contains('╯'));
}

#[test]
fn table_custom_box_style_double() {
    let out = Table::new()
        .box_style(BoxStyle::Double)
        .headers(["Name"])
        .row(["Bob"])
        .render(false);
    assert!(out.contains('╔'));
    assert!(out.contains('═'));
    assert!(out.contains('║'));
    assert!(out.contains('╝'));
}

#[test]
fn table_row_separator_disabled() {
    let out = Table::new()
        .row_separator(false)
        .headers(["ID", "Val"])
        .row(["1", "A"])
        .row(["2", "B"])
        .render(false);
    let lines: Vec<&str> = out.lines().collect();
    let hsep_count = lines
        .iter()
        .filter(|l| l.contains('├') || l.contains('┼'))
        .count();
    assert_eq!(
        hsep_count, 1,
        "expected only header separator, but got {hsep_count}"
    );
}

#[test]
fn table_border_style_applied() {
    let out = Table::new()
        .border_style(Style::new().fg(Color::Yellow))
        .headers(["A"])
        .row(["1"])
        .render(true);
    assert!(out.contains("\x1b[33m"));
}

#[test]
fn table_korean_and_english_mixed_alignment() {
    use wrcli::style::Align;

    let out = Table::new()
        .headers(["도구 이름 (Tool)", "버전 (Ver)", "설명 (Description)"])
        .row(["wrcli 도구", "0.4.0", "Cobra/Viper 스타일 CLI 프레임워크"])
        .row(["tokio 런타임", "1.38", "비동기 async runtime 엔진"])
        .row(["serde 직렬화", "1.0", "Fast serialization 라이브러리"])
        .row(["clap", "4.5", "Argument Parser 라이브러리"])
        .row(["🚀 wrcli 툴", "v0.4.0", "✨ 놀라운 CLI 프레임워크"])
        .align(vec![Align::Left, Align::Center, Align::Right])
        .render(false);

    let border_positions: Vec<Vec<usize>> = out
        .lines()
        .filter(|line| line.contains('│'))
        .map(|line| {
            let mut pos = 0usize;
            let mut col_positions = Vec::new();
            for c in line.chars() {
                if c == '│' {
                    col_positions.push(pos);
                }
                pos += wrcli::style::display_width(&c.to_string());
            }
            col_positions
        })
        .collect();

    assert!(
        border_positions.len() >= 4,
        "expected at least 4 border lines"
    );
    let first = &border_positions[0];
    for (idx, bp) in border_positions.iter().enumerate() {
        assert_eq!(
            bp, first,
            "line {idx} border positions {bp:?} do not match header line {first:?}"
        );
    }
}

#[test]
fn display_width_zero_width_and_dingbats() {
    use wrcli::style::display_width;
    assert_eq!(display_width("e\u{301}"), 1);
    assert_eq!(display_width("\u{2764}\u{fe0f}"), 1);
    assert_eq!(display_width("✓"), 1);
    assert_eq!(display_width("✗"), 1);
    assert_eq!(display_width("한글"), 4);
}

#[test]
fn table_multiline_cell_keeps_column_alignment() {
    let out = Table::new()
        .border(false)
        .headers(["A", "B"])
        .row(["line1\nlongline2", "x"])
        .render(false);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[2].starts_with("line1  "));
    assert!(lines[3].starts_with("longline2  "));
}

#[test]
fn table_plain_output_escapes_line_breaks() {
    let out = Table::new()
        .headers(["A", "B"])
        .row(["x\ny", "p\tq"])
        .render_plain();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1], "x y\tp q");
}

#[test]
fn render_contains_data() {
    let out = Table::new()
        .headers(["Name", "Ver"])
        .row(["wrcli", "0.1.0"])
        .render(false);
    assert!(out.contains("Name"));
    assert!(out.contains("wrcli"));
    assert!(out.contains("0.1.0"));
}

#[test]
fn render_borders() {
    let out = Table::new()
        .headers(["A", "B"])
        .row(["1", "2"])
        .render(false);
    assert!(out.contains('┌'));
    assert!(out.contains('┘'));
    assert!(out.contains('┼'));
}

#[test]
fn no_border() {
    let out = Table::new()
        .headers(["Col1", "Col2"])
        .row(["val1", "val2"])
        .border(false)
        .render(false);
    assert!(!out.contains('┌'));
    assert!(!out.contains('│'));
    assert!(out.contains("Col1"));
    assert!(out.contains("val1"));
}

#[test]
fn empty_returns_empty_string() {
    let out = Table::new().render(false);
    assert!(out.is_empty());
}

#[test]
fn align_right() {
    let out = Table::new()
        .headers(["Amount"])
        .row(["42"])
        .align(vec![Align::Right])
        .render(false);
    assert!(out.contains("42"));
}

#[test]
fn align_center() {
    let out = Table::new()
        .headers(["X"])
        .row(["Y"])
        .align(vec![Align::Center])
        .render(false);
    assert!(out.contains("X"));
    assert!(out.contains("Y"));
}

#[test]
fn multiple_rows() {
    let out = Table::new()
        .headers(["id"])
        .row(["1"])
        .row(["2"])
        .row(["3"])
        .render(false);
    assert!(out.contains('1'));
    assert!(out.contains('2'));
    assert!(out.contains('3'));
}

#[test]
fn missing_cells_use_empty() {
    let out = Table::new()
        .headers(["A", "B", "C"])
        .row(["only-a"])
        .render(false);
    assert!(out.contains("only-a"));
}

#[test]
fn non_ascii_cells_stay_aligned() {
    // With display_width, the border (│) of every row must align at the same position.
    let out = Table::new()
        .headers(["이름", "설명"])
        .row(["wrcli", "설명 텍스트"])
        .row(["ab", "x"])
        .render(false);
    let border_positions: Vec<Vec<usize>> = out
        .lines()
        .map(|line| {
            let mut pos = 0usize;
            line.chars()
                .filter_map(|c| {
                    let w = display_width(&c.to_string());
                    let p = pos;
                    pos += w;
                    if c == '│' { Some(p) } else { None }
                })
                .collect()
        })
        .filter(|v: &Vec<usize>| !v.is_empty())
        .collect();
    assert!(border_positions.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn styled_cells_stay_aligned() {
    let styled_cell = Style::new().bold().fg(Color::Red).apply("wrcli", true);
    let out = Table::new()
        .headers(["Name", "Desc"])
        .row([styled_cell, "CLI framework".to_string()])
        .row(["plain".to_string(), "plain desc".to_string()])
        .render(true);
    let border_positions: Vec<Vec<usize>> = out
        .lines()
        .map(|line| {
            let mut pos = 0usize;
            let mut chars = line.chars().peekable();
            let mut positions = Vec::new();
            while let Some(c) = chars.next() {
                if c == '\x1b'
                    && let Some(&'[') = chars.peek()
                {
                    chars.next();
                    while let Some(&seq_c) = chars.peek() {
                        chars.next();
                        if (seq_c as u32) >= 0x40 && (seq_c as u32) <= 0x7E {
                            break;
                        }
                    }
                    continue;
                }

                let w = display_width(&c.to_string());
                if c == '│' {
                    positions.push(pos);
                }
                pos += w;
            }
            positions
        })
        .filter(|v: &Vec<usize>| !v.is_empty())
        .collect();
    assert!(
        border_positions.windows(2).all(|w| w[0] == w[1]),
        "mismatched borders: {border_positions:?}"
    );
}
