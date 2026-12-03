//! Unary minus: precedence, spans, and the nesting limit it shares with
//! parentheses and blocks.

use rivet_parser::*;

fn expr_of(source: &str) -> Expr {
    let program = parse_source(source).unwrap_or_else(|e| panic!("{source:?}: {e:?}"));
    match program.statements.into_iter().next().unwrap().kind {
        StmtKind::Expr(e) => e,
        other => panic!("expected expression statement, got {other:?}"),
    }
}

fn negate(inner: Expr) -> ExprKind {
    ExprKind::Negate(Box::new(inner))
}

fn int(n: u64, start: usize) -> Expr {
    Expr {
        kind: ExprKind::Int(n),
        span: Span::new(start + 1, start + 2),
    }
}

#[test]
fn a_single_negation_wraps_its_operand() {
    let e = expr_of("-2");
    assert_eq!(e.kind, negate(int(2, 0)));
    assert_eq!(e.span, Span::new(0, 2));
}

#[test]
fn negation_binds_tighter_than_multiplication() {
    // (-2) * 3, not -(2 * 3)
    let e = expr_of("-2 * 3");
    let ExprKind::Binary { left, op, right } = e.kind else {
        panic!("expected binary, got {:?}", e);
    };
    assert_eq!(op.kind, BinaryOpKind::Mul);
    assert_eq!(left.kind, negate(int(2, 0)));
    assert_eq!(right.kind, ExprKind::Int(3));
    assert_eq!(left.span, Span::new(0, 2));
}

#[test]
fn negation_of_a_parenthesized_sum() {
    let e = expr_of("-(1 + 2)");
    let ExprKind::Negate(inner) = e.kind else {
        panic!("expected negate");
    };
    assert!(matches!(inner.kind, ExprKind::Paren(_)));
    assert_eq!(inner.span, Span::new(1, 8));
}

#[test]
fn repeated_negation_nests() {
    let e = expr_of("- - 1");
    let ExprKind::Negate(inner) = e.kind else {
        panic!("expected negate");
    };
    assert!(matches!(inner.kind, ExprKind::Negate(_)));
    assert_eq!(e.span, Span::new(0, 5));
}

#[test]
fn subtraction_is_still_binary() {
    // `a - 1` is subtraction, `a -1` is subtraction, `print -1` is negation.
    assert!(matches!(
        expr_of("a - 1").kind,
        ExprKind::Binary {
            op: BinaryOp {
                kind: BinaryOpKind::Sub,
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        expr_of("a -1").kind,
        ExprKind::Binary {
            op: BinaryOp {
                kind: BinaryOpKind::Sub,
                ..
            },
            ..
        }
    ));
    let program = parse_source("print -1").unwrap();
    let StmtKind::Print(e) = &program.statements[0].kind else {
        panic!("expected print");
    };
    assert_eq!(e.kind, negate(int(1, 6)));
}

#[test]
fn a_negation_may_be_an_operand_and_continue_across_lines_in_parens() {
    assert!(parse_source("print (-1\n* 2)").is_ok());
    assert!(parse_source("let x =\n-1").is_ok());
}

#[test]
fn a_line_starting_with_minus_still_cannot_begin_a_statement() {
    let diagnostics = parse_source("let x = 1\n- 2").unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].message, "expected expression, got '-'");
    assert_eq!(diagnostics[0].span.start, 10);
    assert!(diagnostics[0].help.is_some());
    // A minus at the start of a block or the file is fine.
    assert!(parse_source("-1").is_ok());
    assert!(parse_source("if a {\n-1\n}").is_ok());
}

#[test]
fn a_hundred_and_twenty_eight_negations_are_accepted() {
    let source = format!("{}1", "-".repeat(MAX_NESTING_DEPTH));
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            assert!(parse_source(&source).is_ok());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn too_many_negations_give_a_limit_diagnostic() {
    let source = format!("{}1", "-".repeat(MAX_NESTING_DEPTH + 1));
    let diagnostics = parse_source(&source).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].category, Category::Limit);
    assert_eq!(
        diagnostics[0].message,
        "maximum expression nesting exceeded (limit 128)"
    );
}

#[test]
fn an_extreme_number_of_negations_does_not_crash() {
    // Run on an 8 MiB stack, as above: the limit must stop recursion long before it matters.
    let source = "-".repeat(100_000) + "1";
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let diagnostics = parse_source(&source).unwrap_err();
            assert_eq!(diagnostics.len(), 1);
            assert_eq!(diagnostics[0].category, Category::Limit);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn the_depth_is_released_after_an_error() {
    // The first statement exceeds the limit. The second uses 127 negations
    // inside one parenthesis (128 levels in total), which parses only if the
    // first statement released its depth.
    let first = "-".repeat(MAX_NESTING_DEPTH + 5) + "1";
    let second = format!("(-{}1)", "-".repeat(MAX_NESTING_DEPTH - 2));
    let source = format!(
        "{first}
{second}"
    );
    let (tokens, _) = rivet_lexer::Lexer::new(&source).tokenize();
    let (program, diagnostics) = Parser::new(tokens).parse();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].category, Category::Limit);
    assert_eq!(program.statements.len(), 1);
}
