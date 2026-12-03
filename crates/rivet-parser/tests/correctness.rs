//! Regression tests for inputs the parser used to accept, mis-report or crash on.

use rivet_lexer::Lexer;
use rivet_parser::{
    parse_source, ParseError, Parser, Program, Stmt, TypeAnnotation, MAX_NESTING_DEPTH,
    MAX_OPERATORS_PER_EXPRESSION,
};

fn parse(source: &str) -> Result<Program, ParseError> {
    let tokens = Lexer::new(source).tokenize().expect("tokenization failed");
    Parser::new(tokens).parse()
}

fn ok(source: &str) -> Program {
    parse(source).unwrap_or_else(|e| panic!("{source:?} should parse: {e:?}"))
}

/// Asserts that parsing fails at `line:column` with `message` in the error.
#[track_caller]
fn fails(source: &str, line: usize, column: usize, message: &str) {
    let err = parse(source).expect_err(source);
    assert!(
        err.message.contains(message),
        "{source:?}: message was {:?}",
        err.message
    );
    assert_eq!(
        (err.span.line, err.span.column),
        (line, column),
        "{source:?}: {:?}",
        err.message
    );
}

// --- statement boundaries ----------------------------------------------------

#[test]
fn trailing_tokens_on_the_same_line_are_rejected() {
    let end = "expected end of statement";
    fails("foo(1)", 1, 4, end);
    fails("let x = 12abc", 1, 11, end);
    fails("print x y", 1, 9, end);
    fails("let x = 1 let y = 2", 1, 11, end);
    fails("spawn a spawn b", 1, 9, end);
    fails("if true { print 1 print 2 }", 1, 19, end);
    fails("if a { } print 1", 1, 10, end);
    fails("agent a { } print 1", 1, 13, end);
}

#[test]
fn newlines_braces_and_comments_end_statements() {
    assert_eq!(
        ok("print 1\nprint 2\r\nprint 3 # done\n").statements.len(),
        3
    );
    assert_eq!(
        ok("if true { print 1 } else { print 2 }").statements.len(),
        1
    );
    assert_eq!(ok("if a {\n}\nelse {\n}\nprint 1").statements.len(), 2);
    assert_eq!(ok("").statements.len(), 0);
}

#[test]
fn expressions_still_continue_across_lines() {
    // Unchanged behavior, pinned so that any change to it is deliberate.
    assert_eq!(ok("let x = 1\n- 2").statements.len(), 1);
    assert_eq!(ok("let x =\n1 +\n2").statements.len(), 1);
}

// --- budgets -----------------------------------------------------------------

fn budget(body: &str) -> String {
    format!("agent a {{ budget = {{ {body} }} }}")
}

fn parsed_time(body: &str) -> Option<u64> {
    match &ok(&budget(body)).statements[0] {
        Stmt::Agent(a) => a.budget.as_ref().unwrap().time_secs,
        other => panic!("expected agent, got {other:?}"),
    }
}

#[test]
fn durations_convert_to_seconds() {
    assert_eq!(parsed_time("time = 30s"), Some(30));
    assert_eq!(parsed_time("time = 5m"), Some(300));
    assert_eq!(parsed_time("time = 5 m"), Some(300));
}

#[test]
fn duration_overflow_is_an_error_not_a_panic_or_wrap() {
    let max_minutes = u64::MAX / 60;
    assert_eq!(
        parsed_time(&format!("time = {max_minutes}m")),
        Some(max_minutes * 60)
    );
    assert_eq!(
        parsed_time(&format!("time = {}s", u64::MAX)),
        Some(u64::MAX)
    );
    fails(
        &budget(&format!("time = {}m", max_minutes + 1)),
        1,
        29,
        "duration is too large",
    );
    fails(
        &budget("time = 18446744073709551616s"),
        1,
        29,
        "invalid number",
    );
    fails(&budget("tool_calls = 4294967296"), 1, 35, "invalid number");
}

#[test]
fn duration_unit_must_be_the_identifier_s_or_m() {
    let message = "expected duration unit";
    fails(&budget("time = 5 \"m\""), 1, 31, message);
    fails(&budget("time = 5h"), 1, 30, message);
    fails(&budget("time = 5"), 1, 31, message);
    fails("agent a { budget = { time = 5", 1, 30, message);
}

// --- agent fields ------------------------------------------------------------

#[test]
fn duplicate_fields_are_rejected() {
    fails(
        "agent a {\n  tools = [x]\n  tools = [y]\n}",
        3,
        3,
        "duplicate agent field 'tools'",
    );
    fails(
        "agent a {\n  budget = {}\n  budget = {}\n}",
        3,
        3,
        "duplicate agent field 'budget'",
    );
    fails(
        "agent a {\n  capabilities = [x]\n  capabilities = [x]\n}",
        3,
        3,
        "duplicate agent field 'capabilities'",
    );
    fails(
        &budget("time = 1s time = 2s"),
        1,
        32,
        "duplicate budget field 'time'",
    );
    fails(
        &budget("tool_calls = 1 tool_calls = 2"),
        1,
        37,
        "duplicate budget field 'tool_calls'",
    );
}

#[test]
fn unknown_fields_point_at_the_field_name() {
    fails("agent a {\n  foo = 1\n}", 2, 3, "unknown agent field 'foo'");
    fails(&budget("foo = 1"), 1, 22, "unknown budget field 'foo'");
}

// --- type annotations --------------------------------------------------------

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
fn builtin_and_named_types_still_parse() {
    for (name, expected) in [
        ("i32", TypeAnnotation::I32),
        ("f64", TypeAnnotation::F64),
        ("string", TypeAnnotation::Str),
        ("bool", TypeAnnotation::Bool),
        ("Foo", TypeAnnotation::Named("Foo".to_string())),
    ] {
        match &ok(&format!("let x: {name} = 1")).statements[0] {
            Stmt::Let(s) => assert_eq!(s.type_annotation, Some(expected)),
            other => panic!("expected let, got {other:?}"),
        }
    }
}

// --- positions at end of input ----------------------------------------------

#[test]
fn errors_at_end_of_input_report_the_end_position() {
    fails("let x =", 1, 8, "got end of file");
    fails("if true {\n  print 1\n", 3, 1, "got end of file");
    fails("agent a {", 1, 10, "got end of file");
    fails("print (1", 1, 9, "got end of file");
}

#[test]
fn a_hand_built_empty_token_list_is_an_error_not_a_panic() {
    assert!(Parser::new(Vec::new()).parse().is_err());
}

// --- recursion limits --------------------------------------------------------

/// Runs on a 1 MiB stack, the default size of a Windows main thread.
fn on_small_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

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
            let err = parse(&source).expect_err("should exceed the nesting limit");
            assert!(
                err.message.contains("nesting is too deep"),
                "{}",
                err.message
            );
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
            let err = parse(&source).expect_err("should exceed the operator limit");
            assert!(
                err.message.contains("too many operators"),
                "{}",
                err.message
            );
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
        assert!(matches!(program.statements[0], Stmt::If(_)));
    });
}

// --- arbitrary input ---------------------------------------------------------

/// Deterministic pseudo-random token soup: the front end may reject it but must
/// never panic. This is a smoke test, not a substitute for coverage-guided fuzzing.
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
        "tool_calls",
        "capabilities",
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
        let _ = parse_source(&source);
    }
}
