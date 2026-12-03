//! Grammar of functions, `return` and calls.

use rivet_parser::*;

fn ok(source: &str) -> Vec<Stmt> {
    parse_source(source)
        .unwrap_or_else(|e| panic!("{source:?}: {e:?}"))
        .statements
}

fn first_error(source: &str) -> String {
    parse_source(source).expect_err(source)[0].message.clone()
}

#[test]
fn declarations() {
    for source in [
        "fn f() {}",
        "fn f() -> i32 { return 1 }",
        "fn f(a: i32, b: string) {}",
        "fn f(\n  a: i32,\n  b: i64\n) -> bool\n{\n}",
    ] {
        assert!(matches!(ok(source)[0].kind, StmtKind::Fn(_)), "{source:?}");
    }
}

#[test]
fn malformed_declarations() {
    for (source, message) in [
        ("fn () {}", "expected a name"),
        ("fn f {}", "expected '('"),
        ("fn f(a) {}", "expected ':'"),
        ("fn f(a: i32,) {}", "expected a name"),
        ("fn f(a: i32 b: i32) {}", "expected ')'"),
        ("fn f() -> {}", "expected type"),
        ("fn f() 1", "expected '{'"),
        ("let fn = 1", "expected a name"),
        ("let return = 1", "expected a name"),
    ] {
        let found = first_error(source);
        assert!(found.contains(message), "{source:?}: {found}");
    }
}

#[test]
fn calls() {
    for source in [
        "f()",
        "f(1, g(2), -x + 1)",
        "f(\n  1,\n  2\n)",
        "print f(1) * g()",
    ] {
        assert_eq!(ok(source).len(), 1, "{source:?}");
    }
    for source in ["f(1,)", "f(,1)", "f(1 2)", "f(1", "a.b()", "f()()"] {
        assert!(parse_source(source).is_err(), "{source:?}");
    }
}

#[test]
fn a_line_starting_with_a_parenthesis_is_not_a_call() {
    assert_eq!(ok("print f\n(1)").len(), 2);
    // Not even inside parentheses.
    assert!(parse_source("print (f\n(1))").is_err());
}

#[test]
fn return_takes_a_value_only_from_its_own_line() {
    let body = |source: &str| match ok(source).remove(0).kind {
        StmtKind::Fn(f) => f.body.statements,
        other => panic!("{other:?}"),
    };
    let split = body("fn f() {\n return\n 1\n}");
    assert_eq!(split.len(), 2);
    assert!(matches!(split[0].kind, StmtKind::Return(None)));
    assert!(matches!(
        body("fn f() { return 1 +\n 2 }")[0].kind,
        StmtKind::Return(Some(_))
    ));
}

#[test]
fn calls_count_toward_the_nesting_limit() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let nested = |n: usize| format!("{}1{}", "f(".repeat(n), ")".repeat(n));
            ok(&nested(MAX_NESTING_DEPTH));
            assert!(first_error(&nested(MAX_NESTING_DEPTH + 1)).contains("nesting exceeded"));
            assert!(first_error(&nested(100_000)).contains("nesting exceeded"));
        })
        .unwrap()
        .join()
        .unwrap();
}
