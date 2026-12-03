//! Source positions: spans are byte offsets, lines and columns are 1-indexed,
//! and columns count characters.

use rivet_lexer::{LexError, Lexer, Token, TokenKind};

fn lex(source: &str) -> Vec<Token> {
    Lexer::new(source).tokenize().expect("tokenization failed")
}

fn lex_err(source: &str) -> LexError {
    Lexer::new(source)
        .tokenize()
        .expect_err("expected a lex error")
}

#[test]
fn spans_are_byte_offsets_that_slice_the_source() {
    // 'é' is 2 bytes, '日' is 3 bytes.
    let source = "let é = \"日本\" # ñ\nprint é";
    let tokens = lex(source);
    let slices: Vec<&str> = tokens
        .iter()
        .map(|t| &source[t.span.start..t.span.end])
        .collect();
    assert_eq!(slices, ["let", "é", "=", "\"日本\"", "print", "é", ""]);
}

#[test]
fn columns_count_characters_not_bytes() {
    let tokens = lex("é = 1");
    assert_eq!((tokens[1].span.line, tokens[1].span.column), (1, 3));
}

#[test]
fn eof_span_points_at_the_end_of_the_source() {
    let source = "print é\n";
    let eof = lex(source).pop().unwrap();
    assert_eq!(eof.kind, TokenKind::Eof);
    assert_eq!((eof.span.start, eof.span.end), (source.len(), source.len()));
    assert_eq!((eof.span.line, eof.span.column), (2, 1));
}

#[test]
fn newline_before_marks_line_breaks() {
    let tokens = lex("a b\nc # comment\r\nd \"x\ny\" e");
    let flags: Vec<bool> = tokens.iter().map(|t| t.newline_before).collect();
    // a, b, c, d, string, e, eof. A newline inside a string does not count.
    assert_eq!(flags, [false, false, true, true, false, false, false]);
}

#[test]
fn a_leading_byte_order_mark_is_skipped() {
    let source = "\u{feff}print 1";
    let tokens = lex(source);
    assert_eq!(tokens[0].kind, TokenKind::Print);
    assert_eq!((tokens[0].span.start, tokens[0].span.column), (3, 1));
    assert_eq!(&source[tokens[0].span.start..tokens[0].span.end], "print");
}

#[test]
fn a_byte_order_mark_elsewhere_is_still_an_error() {
    assert_eq!(lex_err("print \u{feff}1").column, 7);
}

#[test]
fn unknown_escape_points_at_the_escaped_character() {
    let err = lex_err("\"a\\q\"");
    assert_eq!((err.line, err.column), (1, 4));
}

#[test]
fn backslash_newline_reports_a_valid_position() {
    // Previously reported column 0.
    let err = lex_err("\"a\\\nb\"");
    assert_eq!((err.line, err.column), (1, 4));
    assert!(err.message.contains("\\n"), "{}", err.message);
}
