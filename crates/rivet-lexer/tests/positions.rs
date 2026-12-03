//! Source positions: spans are byte offsets; lines and columns are 1-indexed
//! and derived from the source, with columns counting characters.

use rivet_lexer::{Category, Diagnostic, Lexer, Location, SourceFile, Span, Token, TokenKind};

fn lex(source: &str) -> Vec<Token> {
    let (tokens, diagnostics) = Lexer::new(source).tokenize();
    assert_eq!(diagnostics, [], "{source:?}");
    tokens
}

fn errors(source: &str) -> Vec<Diagnostic> {
    Lexer::new(source).tokenize().1
}

fn at(source: &str, offset: usize) -> (usize, usize) {
    let Location { line, column } = SourceFile::new("t", source).location(offset);
    (line, column)
}

#[test]
fn spans_are_byte_offsets_that_slice_the_source() {
    // 'é' is 2 bytes, '日' is 3 bytes, '𝑥' is 4 bytes.
    let source = "let é = \"日本\" # ñ\nprint 𝑥";
    let slices: Vec<&str> = lex(source)
        .iter()
        .map(|t| &source[t.span.start..t.span.end])
        .collect();
    assert_eq!(slices, ["let", "é", "=", "\"日本\"", "print", "𝑥", ""]);
}

#[test]
fn columns_count_characters_not_bytes_and_a_tab_is_one() {
    assert_eq!(at("é = 1", 3), (1, 3));
    assert_eq!(at("\t𝑥 y", 6), (1, 4));
}

#[test]
fn locations_across_line_endings() {
    let source = "a\r\nbb\n\nc";
    assert_eq!(at(source, 0), (1, 1));
    assert_eq!(at(source, 1), (1, 2)); // the '\r'
    assert_eq!(at(source, 3), (2, 1));
    assert_eq!(at(source, 6), (3, 1)); // empty line
    assert_eq!(at(source, source.len()), (4, 2));

    let file = SourceFile::new("t", source);
    let lines: Vec<&str> = (1..=4).map(|n| file.line_text(n)).collect();
    assert_eq!(lines, ["a", "bb", "", "c"]);
    assert_eq!(file.line_text(0), "");
    assert_eq!(file.line_text(5), "");
}

#[test]
fn end_of_file_positions() {
    for (source, expected) in [
        ("", (1, 1)),
        ("x", (1, 2)),
        ("x\n", (2, 1)),
        ("x\r\n", (2, 1)),
        ("print é", (1, 8)),
        ("\u{feff}", (1, 1)),
    ] {
        let eof = lex(source).pop().unwrap();
        assert_eq!(eof.kind, TokenKind::Eof);
        assert_eq!(eof.span, Span::new(source.len(), source.len()));
        assert_eq!(at(source, eof.span.start), expected, "{source:?}");
    }
}

#[test]
fn out_of_range_and_mid_character_offsets_do_not_panic() {
    assert_eq!(at("é", 1), (1, 1));
    assert_eq!(at("ab", 99), (1, 3));
    assert_eq!(at("", 99), (1, 1));
}

#[test]
fn a_leading_byte_order_mark_is_skipped() {
    let source = "\u{feff}print 1";
    let tokens = lex(source);
    assert_eq!(tokens[0].kind, TokenKind::Print);
    assert_eq!(&source[tokens[0].span.start..tokens[0].span.end], "print");
    assert_eq!(at(source, tokens[0].span.start), (1, 1));
}

#[test]
fn newline_before_marks_line_breaks() {
    let flags: Vec<bool> = lex("a b\nc # comment\r\nd \"x\ny\" e")
        .iter()
        .map(|t| t.newline_before)
        .collect();
    // a, b, c, d, string, e, eof. A newline inside a string does not count.
    assert_eq!(flags, [false, false, true, true, false, false, false]);
}

#[test]
fn lexing_continues_after_every_error() {
    let source = "@ ! \u{feff}\nlet & = 1";
    let diagnostics = errors(source);
    let found: Vec<&str> = diagnostics
        .iter()
        .map(|d| &source[d.span.start..d.span.end])
        .collect();
    assert_eq!(found, ["@", "!", "\u{feff}", "&"]);
    assert!(diagnostics.iter().all(|d| d.category == Category::Lexical));

    let (tokens, _) = Lexer::new(source).tokenize();
    let invalid = tokens.iter().filter(|t| t.kind == TokenKind::Error).count();
    assert_eq!(invalid, 4);
    assert_eq!(tokens.last().unwrap().kind, TokenKind::Eof);
}

#[test]
fn bad_escapes_cover_the_backslash_and_character() {
    let source = "\"a\\qb\\é\" print";
    let found: Vec<&str> = errors(source)
        .iter()
        .map(|d| &source[d.span.start..d.span.end])
        .collect();
    assert_eq!(found, ["\\q", "\\é"]);
    // The string is still one token, so what follows lexes normally.
    let (tokens, _) = Lexer::new(source).tokenize();
    let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds, [TokenKind::String, TokenKind::Print, TokenKind::Eof]);
}

#[test]
fn unterminated_strings_cover_the_rest_of_the_input() {
    for source in ["print \"abc\nmore", "print \"abc\\"] {
        let diagnostics = errors(source);
        assert_eq!(diagnostics.len(), 1, "{source:?}");
        assert_eq!(diagnostics[0].message, "unterminated string literal");
        assert_eq!(diagnostics[0].span, Span::new(6, source.len()));
    }
}

#[test]
fn lexical_diagnostics_are_capped() {
    assert_eq!(
        errors(&"@".repeat(10_000)).len(),
        rivet_lexer::MAX_DIAGNOSTICS
    );
}
