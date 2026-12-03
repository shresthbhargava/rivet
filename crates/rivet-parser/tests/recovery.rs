//! One run reports several independent errors, without cascades.

use rivet_parser::*;

/// `line:column category message` for every diagnostic.
fn report(source: &str) -> Vec<String> {
    let file = SourceFile::new("t", source);
    parse_source(source)
        .expect_err(source)
        .iter()
        .map(|d| {
            let at = file.location(d.span.start);
            let category = d.category.as_str();
            format!("{}:{} {category}: {}", at.line, at.column, d.message)
        })
        .collect()
}

#[test]
fn independent_errors_are_all_reported() {
    assert_eq!(
        report("let = 1\nprint 2\nfoo(1)\nlet y: = 3\nprint )\n"),
        [
            "1:5 syntax: expected a name, got '='",
            "3:4 syntax: expected end of statement, got '('",
            "4:8 syntax: expected type, got '='",
            "5:7 syntax: expected expression, got ')'",
        ]
    );
}

#[test]
fn the_next_statement_is_not_swallowed() {
    // The failing token is the first one of the next line.
    assert_eq!(
        report("let x\nlet = 2"),
        [
            "2:1 syntax: expected '=', got 'let'",
            "2:5 syntax: expected a name, got '='",
        ]
    );
    assert_eq!(
        report("print (1\nprint 2 3"),
        [
            "2:1 syntax: expected ')', got 'print'",
            "2:9 syntax: expected end of statement, got '3'",
        ]
    );
}

#[test]
fn errors_inside_blocks_do_not_abandon_the_block() {
    assert_eq!(
        report("if a {\n  let = 1\n  print )\n} else {\n  1 2\n}\nlet = 3"),
        [
            "2:7 syntax: expected a name, got '='",
            "3:9 syntax: expected expression, got ')'",
            "5:5 syntax: expected end of statement, got '2'",
            "7:5 syntax: expected a name, got '='",
        ]
    );
    assert_eq!(
        report("if a { print }\nprint )"),
        [
            "1:14 syntax: expected expression, got '}'",
            "2:7 syntax: expected expression, got ')'",
        ]
    );
}

#[test]
fn a_broken_header_skips_its_whole_block() {
    assert_eq!(
        report("if a b {\n  print 1\n} else {\n  print 2\n}\nprint )"),
        [
            "1:6 syntax: expected '{', got 'b'",
            "6:7 syntax: expected expression, got ')'",
        ]
    );
}

#[test]
fn stray_closers_and_else() {
    assert_eq!(
        report("}\nelse { print 1 }\n} }\nprint 1 }"),
        [
            "1:1 syntax: unmatched '}'",
            "2:1 syntax: 'else' without a matching 'if'",
            "3:1 syntax: unmatched '}'",
            "4:9 syntax: unmatched '}'",
        ]
    );
}

#[test]
fn a_lexical_error_is_not_repeated_as_a_syntax_error() {
    assert_eq!(
        report("let @ = 1\nprint 1 & 2\nlet x = !"),
        [
            "1:5 lexical: unexpected character '@'",
            "2:9 lexical: unexpected character '&'",
            "3:9 lexical: unexpected character '!'",
        ]
    );
}

#[test]
fn an_unterminated_string_is_a_single_error() {
    for source in [
        "print \"abc",
        "if a {\n  print \"abc\n}",
        "let x = (\"abc",
        "\"abc",
    ] {
        let found = report(source);
        assert_eq!(found.len(), 1, "{source:?}: {found:?}");
        assert!(found[0].contains("unterminated"), "{found:?}");
    }
}

#[test]
fn lexical_and_syntax_errors_are_merged_in_source_order() {
    assert_eq!(
        report("let = 1\nprint \"\\q\"\nprint )"),
        [
            "1:5 syntax: expected a name, got '='",
            "2:8 lexical: unknown escape sequence '\\q'",
            "3:7 syntax: expected expression, got ')'",
        ]
    );
}

#[test]
fn nested_unclosed_blocks_report_once() {
    assert_eq!(report("if a {\nif b {\nif c {").len(), 1);
}

#[test]
fn diagnostics_are_capped_and_ordered() {
    for source in [
        "let = 1\n".repeat(5000),
        "@ let = 1\n".repeat(5000),
        format!("if a {{\n{}}}", ")\n".repeat(5000)),
    ] {
        let diagnostics = parse_source(&source).unwrap_err();
        assert_eq!(diagnostics.len(), MAX_DIAGNOSTICS);
        assert!(diagnostics
            .windows(2)
            .all(|w| w[0].span.start <= w[1].span.start));
    }
}

#[test]
fn the_partial_program_keeps_the_statements_that_parsed() {
    let (tokens, _) = rivet_lexer::Lexer::new("print 1\nlet = 2\nprint 3").tokenize();
    let (program, diagnostics) = Parser::new(tokens).parse();
    assert_eq!(program.statements.len(), 2);
    assert_eq!(diagnostics.len(), 1);
}
