//! Regression tests for the grammar: statement boundaries, line continuation,
//! type annotations, limits and robustness.

use rivet_parser::*;

fn ok(source: &str) -> Program {
    parse_source(source).unwrap_or_else(|e| panic!("{source:?} should parse: {e:?}"))
}

fn errors(source: &str) -> Vec<String> {
    let diagnostics = parse_source(source).expect_err("should not parse");
    diagnostics.into_iter().map(|d| d.message).collect()
}

/// Asserts there is exactly one error, at `line:column`, containing `message`.
#[track_caller]
fn fails(source: &str, line: usize, column: usize, message: &str) -> Diagnostic {
    let mut diagnostics = parse_source(source).expect_err(source);
    assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:#?}");
    let diagnostic = diagnostics.remove(0);
    assert!(
        diagnostic.message.contains(message),
        "{source:?}: message was {:?}",
        diagnostic.message
    );
    let location = SourceFile::new("t", source).location(diagnostic.span.start);
    assert_eq!(
        (location.line, location.column),
        (line, column),
        "{source:?}: {}",
        diagnostic.message
    );
    diagnostic
}

fn count(source: &str) -> usize {
    ok(source).statements.len()
}

// --- statement boundaries ----------------------------------------------------

#[test]
fn trailing_tokens_on_the_same_line_are_rejected() {
    let end = "expected end of statement";
    fails("foo(1)", 1, 4, end);
    fails("let x = 12abc", 1, 11, end);
    fails("print x y", 1, 9, end);
    fails("let x = 1 let y = 2", 1, 11, end);
    fails("if true { print 1 print 2 }", 1, 19, end);
    fails("if a { } print 1", 1, 10, end);
}

#[test]
fn newlines_braces_and_comments_end_statements() {
    assert_eq!(count("print 1\nprint 2\r\nprint 3 # done\n"), 3);
    assert_eq!(count("if true { print 1 } else { print 2 }"), 1);
    assert_eq!(count(""), 0);
}

#[test]
fn semicolons_are_not_supported() {
    for source in ["print 1;", "print 1;\n", "if a { print 1; }"] {
        let diagnostic = &parse_source(source).unwrap_err()[0];
        assert_eq!(
            diagnostic.message, "semicolons are not supported",
            "{source:?}"
        );
        assert!(diagnostic.help.is_some());
    }
    fails(";", 1, 1, "semicolons are not supported");
}

// --- line continuation -------------------------------------------------------

#[test]
fn an_incomplete_statement_continues_onto_the_next_line() {
    for source in [
        "let\nx = 1",
        "let x\n= 1",
        "let x =\n1",
        "let x:\ni64 = 1",
        "let x\n: i64 = 1",
        "print\n1",
        "print 1 +\n2",
        "print 1 ==\n\n# comment\n2",
        "print a.\nb",
        "if\na {}",
        "if a\n{}",
        "if a {}\nelse\n{}",
        "const x = 2 *\n(3)",
    ] {
        assert_eq!(count(source), 1, "{source:?}");
    }
}

#[test]
fn newlines_are_whitespace_inside_parentheses() {
    for source in [
        "print (\n1\n+ 2\n)",
        "print (a\n.b)",
        "print ((1)\n* 2)",
        "print (1\n<\n2)",
    ] {
        assert_eq!(count(source), 1, "{source:?}");
    }
}

#[test]
fn a_complete_statement_does_not_continue() {
    // Each of these would parse differently if lines were joined.
    assert_eq!(count("a\n(b)"), 2);
    assert_eq!(count("print x\n(y)"), 2);
    assert_eq!(count("let x = y\n(z + 1)"), 2);
    assert_eq!(count("if a {}\n(b)"), 2);

    // A leading operator starts a new statement, and no statement can start
    // with one. Joining the lines would silently change the meaning.
    for (source, column) in [
        ("let x = 1\n- 2", 1),
        ("let x = 1\n+ 2", 1),
        ("print a\n* b", 1),
        ("print a\n== b", 1),
        ("print a\n.b", 1),
        ("let x = 1\n  < 2", 3),
    ] {
        let diagnostic = fails(source, 2, column, "expected expression");
        let help = diagnostic.help.expect(source);
        assert!(help.contains("does not continue"), "{help}");
    }
}

#[test]
fn the_condition_of_an_if_does_not_continue_with_a_leading_operator() {
    let diagnostic = fails("if x\n== 1 {\n  print x\n}", 2, 1, "expected '{'");
    assert!(diagnostic.help.is_some());
}

#[test]
fn closing_a_parenthesis_restores_newline_termination() {
    assert_eq!(count("print (1)\nprint 2"), 2);
    fails("print (1)\n+ 2", 2, 1, "expected expression");
    // An error inside parentheses does not leave newlines ignored.
    let found = errors("print (1 2)\nprint 3\n- 4");
    assert_eq!(found.len(), 2, "{found:?}");
}

// --- removed and reserved syntax ---------------------------------------------

#[test]
fn agent_words_are_reserved() {
    for word in ["agent", "behavior", "message", "on", "send", "spawn"] {
        fails(&format!("{word} x"), 1, 1, "is reserved but not supported");
        fails(&format!("let {word} = 1"), 1, 5, "expected a name");
    }
}

#[test]
fn a_whole_agent_block_is_one_error() {
    let source = "agent researcher {\n  tools = [web]\n  budget = { time = 30s }\n}\nprint 1";
    fails(source, 1, 1, "'agent' is reserved");
}

#[test]
fn former_agent_field_names_are_ordinary_names() {
    assert_eq!(
        count("let tools = 1\nlet budget = 2\nlet capabilities = 3"),
        3
    );
}

// --- types and literals ------------------------------------------------------

#[test]
fn type_annotations_must_be_identifiers() {
    fails("let x: = = 5", 1, 8, "expected type, got '='");
    fails("let x: 5 = 1", 1, 8, "expected type, got '5'");
    fails(
        "let x: \"i32\" = 1",
        1,
        8,
        "expected type, got a string literal",
    );
    fails("const x: if = 1", 1, 10, "expected type, got 'if'");
    fails("let x:", 1, 7, "expected type, got end of file");
}

#[test]
fn builtin_and_named_types_parse() {
    for (name, expected) in [
        ("i32", TypeKind::I32),
        ("i64", TypeKind::I64),
        ("f64", TypeKind::F64),
        ("bool", TypeKind::Bool),
        ("string", TypeKind::String),
        ("unit", TypeKind::Unit),
        ("Foo", TypeKind::Named("Foo".to_string())),
    ] {
        match &ok(&format!("let x: {name} = 1")).statements[0].kind {
            StmtKind::Let(b) => assert_eq!(b.ty.as_ref().unwrap().kind, expected),
            other => panic!("expected let, got {other:?}"),
        }
    }
}

#[test]
fn integer_literals_are_limited_to_i64_by_the_parser() {
    // Range checks for narrower types belong to the type checker.
    ok("let x = 2147483648");
    ok("let x = 9223372036854775807");
    fails(
        "let x = 9223372036854775808",
        1,
        9,
        "integer literal is too large",
    );
}

// --- end of input -------------------------------------------------------------

#[test]
fn errors_at_end_of_input_report_the_end_position() {
    fails("let x =", 1, 8, "got end of file");
    fails("let x =\n", 2, 1, "got end of file");
    fails(
        "if true {\n  print 1\n",
        3,
        1,
        "expected '}', got end of file",
    );
    fails("print (1", 1, 9, "expected ')', got end of file");
    fails("print é +", 1, 10, "got end of file");
    fails("if a", 1, 5, "expected '{'");
}

#[test]
fn a_hand_built_token_list_without_eof_is_accepted() {
    let (program, diagnostics) = Parser::new(Vec::new()).parse();
    assert!(program.statements.is_empty() && diagnostics.is_empty());
}

// --- recursion limits --------------------------------------------------------

/// Runs on an 8 MiB stack, the default size of a Windows main thread.
fn on_small_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

const NESTING: &str = "maximum expression nesting exceeded (limit 128)";

fn parens(n: usize) -> String {
    format!("{}1{}", "(".repeat(n), ")".repeat(n))
}

fn ifs(n: usize) -> String {
    format!("{}{}", "if true {".repeat(n), "}".repeat(n))
}

fn sum(operators: usize) -> String {
    format!("1{}", "+1".repeat(operators))
}

#[test]
fn nesting_up_to_the_limit_parses() {
    on_small_stack(|| {
        ok(&parens(MAX_NESTING_DEPTH));
        ok(&ifs(MAX_NESTING_DEPTH));
        // Siblings do not accumulate depth.
        ok(&format!(
            "{}\n{}",
            parens(MAX_NESTING_DEPTH),
            parens(MAX_NESTING_DEPTH)
        ));
    });
}

#[test]
fn nesting_past_the_limit_is_an_error_not_a_crash() {
    on_small_stack(|| {
        for source in [
            parens(MAX_NESTING_DEPTH + 1),
            ifs(MAX_NESTING_DEPTH + 1),
            parens(100_000),
            ifs(100_000),
            "(".repeat(100_000),
            // Blocks and parentheses share one budget.
            format!(
                "{}print {}{}",
                "if true {".repeat(100),
                parens(100),
                "}".repeat(100)
            ),
        ] {
            assert_eq!(errors(&source), [(NESTING.to_string())]);
        }
    });
}

#[test]
fn operator_limit_bounds_expression_trees() {
    on_small_stack(|| {
        let program = ok(&sum(MAX_OPERATORS_PER_EXPRESSION));
        // Walking, cloning, comparing and dropping the largest tree is safe.
        assert_eq!(program.clone(), program);
        // The limit is per expression, not per program.
        ok(&format!(
            "{}\n{}",
            sum(MAX_OPERATORS_PER_EXPRESSION),
            sum(MAX_OPERATORS_PER_EXPRESSION)
        ));

        for source in [
            sum(MAX_OPERATORS_PER_EXPRESSION + 1),
            sum(100_000),
            // Parentheses cannot be used to reset the count.
            format!("({}) + ({})", sum(300), sum(300)),
        ] {
            assert!(errors(&source)[0].contains("too many operators"));
        }
    });
}

#[test]
fn largest_accepted_tree_in_deepest_blocks_is_safe() {
    on_small_stack(|| {
        let source = format!(
            "{}print {}{}",
            "if true {".repeat(MAX_NESTING_DEPTH),
            sum(MAX_OPERATORS_PER_EXPRESSION),
            "}".repeat(MAX_NESTING_DEPTH)
        );
        let program = ok(&source);
        assert_eq!(program.clone(), program);
        assert!(matches!(program.statements[0].kind, StmtKind::If(_)));
    });
}

#[test]
fn largest_tree_wrapped_in_deepest_parentheses_is_safe() {
    on_small_stack(|| {
        let source = format!(
            "{}{}{}",
            "(".repeat(MAX_NESTING_DEPTH),
            sum(MAX_OPERATORS_PER_EXPRESSION),
            ")".repeat(MAX_NESTING_DEPTH)
        );
        let program = ok(&source);
        assert_eq!(program.clone(), program);
    });
}

// --- arbitrary input ---------------------------------------------------------

/// Deterministic pseudo-random token soup: the front end may reject it but must
/// never panic, and every diagnostic must point inside the source and render.
/// This is a smoke test, not a substitute for coverage-guided fuzzing.
#[test]
fn arbitrary_token_sequences_never_panic() {
    const PIECES: &[&str] = &[
        "agent",
        "if",
        "else",
        "let",
        "const",
        "print",
        "spawn",
        "send",
        "true",
        "x",
        "s",
        "m",
        "tools",
        "budget",
        "time",
        "i64",
        "unit",
        "0",
        "99999999999999999999",
        "\"",
        "\\",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        "=",
        "==",
        "!",
        "<",
        "+",
        "-",
        "*",
        "/",
        ".",
        ",",
        ":",
        ";",
        "#",
        "é",
        "\u{feff}",
        " ",
        "\n",
        "\r",
        "\t",
    ];
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move |bound: usize| {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as usize
    };
    for _ in 0..20_000 {
        let source: String = (0..next(40))
            .map(|_| format!("{} ", PIECES[next(PIECES.len())]))
            .collect();
        let Err(diagnostics) = parse_source(&source) else {
            continue;
        };
        assert!(!diagnostics.is_empty(), "{source:?}");
        let file = SourceFile::new("soup", source.as_str());
        for d in diagnostics {
            assert!(d.span.start <= d.span.end, "{source:?}: {d:?}");
            assert!(
                source.get(d.span.start..d.span.end).is_some(),
                "{source:?}: {d:?}"
            );
            assert!(d.render(&file).starts_with("error["));
        }
    }
}
