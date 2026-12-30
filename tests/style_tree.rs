use wrcli::style::{Color, Style, Tree};

#[test]
fn render_contains_labels() {
    let tree = Tree::new("root")
        .child(Tree::new("child1"))
        .child(Tree::new("child2"));
    let out = tree.render(false);
    assert!(out.contains("root"));
    assert!(out.contains("child1"));
    assert!(out.contains("child2"));
}

#[test]
fn render_nested_structure() {
    let tree = Tree::new("root").child(Tree::new("mid").child(Tree::new("leaf")));
    let out = tree.render(false);
    assert!(out.contains("mid"));
    assert!(out.contains("leaf"));
}

#[test]
fn tree_uses_branch_chars() {
    let tree = Tree::new("root")
        .child(Tree::new("kid1"))
        .child(Tree::new("kid2"));
    let out = tree.render(false);
    assert!(out.contains('├'));
    assert!(out.contains('└'));
}

#[test]
fn ansi_codes_when_styled() {
    let tree = Tree::new("root").child(Tree::new("kid"));
    let out = tree.render(true);
    assert!(out.contains("\x1b["));
}

#[test]
fn default_style_applied_when_styled() {
    let tree = Tree::new("root")
        .style(Style::new().fg(Color::Green))
        .child(Tree::new("kid"));
    let out = tree.render(true);
    assert!(out.contains("\x1b["));
    assert!(out.contains("kid"));
}

#[test]
fn guide_style_applied() {
    let tree = Tree::new("root")
        .style(Style::new().fg(Color::Green))
        .guide_style(Style::new().fg(Color::Yellow))
        .child(Tree::new("kid"));
    let out = tree.render(true);
    let yellow_branch = Style::new().fg(Color::Yellow).apply("└── ", true);
    assert!(out.contains(&yellow_branch));
}

#[test]
fn multiline_label_indented() {
    let tree = Tree::new("root")
        .child(Tree::new("line1\nline2"))
        .child(Tree::new("kid2"));
    let out = tree.render(false);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "root");
    assert_eq!(lines[1], "├── line1");
    assert_eq!(lines[2], "│   line2");
    assert_eq!(lines[3], "└── kid2");
}

#[test]
fn child_guide_style_does_not_restyle_ancestor_prefix() {
    let mid_guide = Style::new().fg(Color::Green);
    let deep_guide = Style::new().fg(Color::Cyan);
    let tree = Tree::new("root")
        .style(Style::new().fg(Color::Yellow))
        .guide_style(Style::new().fg(Color::Yellow))
        .child(
            Tree::new("a")
                .guide_style(mid_guide.clone())
                .child(Tree::new("b").child(Tree::new("deep").guide_style(deep_guide.clone()))),
        )
        .child(Tree::new("c"));
    let out = tree.render(true);
    let mid_seg = mid_guide.apply("│   ", true);
    let deep_seg = deep_guide.apply("│   ", true);
    let deep_line = out.lines().find(|l| l.contains("deep")).unwrap();
    assert!(
        deep_line.contains(&mid_seg),
        "expected mid guide prefix: {deep_line:?}"
    );
    assert!(
        !deep_line.contains(&deep_seg),
        "deep guide restyled ancestor prefix: {deep_line:?}"
    );
}
