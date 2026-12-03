//! Exact text of rendered diagnostics.

use rivet_lexer::{Category, Diagnostic, SourceFile, Span};

fn render(source: &str, start: usize, end: usize) -> String {
    let file = SourceFile::new("f.rivet", source);
    Diagnostic::new(Category::Syntax, Span::new(start, end), "bad").render(&file)
}

/// The source line and the caret line.
fn snippet(source: &str, start: usize, end: usize) -> (String, String) {
    let rendered = render(source, start, end);
    let lines: Vec<&str> = rendered.lines().collect();
    (lines[3].to_string(), lines[4].to_string())
}

#[test]
fn full_layout_with_help() {
    let file = SourceFile::new("f.rivet", "let a = 1\nfoo(1)\n");
    let rendered = Diagnostic::new(Category::Lexical, Span::new(13, 14), "no calls")
        .with_help("remove it")
        .render(&file);
    assert_eq!(
        rendered,
        "error[lexical]: no calls\n\
         \x20--> f.rivet:2:4\n\
         \x20 |\n\
         2 | foo(1)\n\
         \x20 |    ^\n\
         \x20 = help: remove it\n"
    );
}

#[test]
fn gutter_widens_with_the_line_number() {
    let source = format!("{}x y", "\n".repeat(99));
    assert_eq!(
        render(&source, 101, 102),
        "error[syntax]: bad\n\
         \x20  --> f.rivet:100:3\n\
         \x20   |\n\
         100 | x y\n\
         \x20   |   ^\n"
    );
}

#[test]
fn carets_cover_characters_not_bytes() {
    let (line, carets) = snippet("é = \"日本\"", 5, 13);
    assert_eq!(line, "1 | é = \"日本\"");
    assert_eq!(carets, "  |     ^^^^");
}

#[test]
fn end_of_file_gets_one_caret_after_the_last_character() {
    assert_eq!(snippet("let x =", 7, 7).1, "  |        ^");
    assert_eq!(snippet("", 0, 0), ("1 | ".into(), "  | ^".into()));
    // After a final newline the position is on an empty line.
    assert!(render("a\n", 2, 2).contains("f.rivet:2:1"));
}

#[test]
fn multi_line_spans_underline_the_first_line_only() {
    assert_eq!(snippet("x \"ab\ncd", 2, 8).1, "  |   ^^^");
}

#[test]
fn tabs_are_kept_so_carets_line_up() {
    assert_eq!(snippet("\tfoo bar", 5, 8).1, "  | \t    ^^^");
}

#[test]
fn terminal_control_and_direction_characters_are_replaced() {
    let rendered = render("a \u{1b}[31m \u{202e} \r b", 0, 1);
    assert!(!rendered.contains('\u{1b}'), "{rendered:?}");
    assert!(!rendered.contains('\u{202e}'), "{rendered:?}");
    assert!(!rendered.contains('\r'), "{rendered:?}");
    assert!(rendered.contains("a \u{fffd}[31m \u{fffd} \u{fffd} b"));
}

#[test]
fn very_long_lines_are_windowed_around_the_error() {
    let source = format!("{}@{}", "a".repeat(5000), "b".repeat(5000));
    let (line, carets) = snippet(&source, 5000, 5001);
    assert!(line.len() < 120, "{}", line.len());
    assert!(line.starts_with("1 | ...") && line.ends_with("..."));
    let caret = carets.find('^').unwrap();
    assert_eq!(line.chars().nth(caret), Some('@'));
    // A span longer than the window is clipped to it.
    assert!(snippet(&source, 0, 10_000).1.len() < 120);
}
