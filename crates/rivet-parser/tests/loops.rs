//! Grammar of `let mut`, assignment, `while`, `break` and `continue`.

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
fn mutability_is_recorded() {
    for (source, expected) in [("let x = 1", false), ("let mut x = 1", true)] {
        match &ok(source)[0].kind {
            StmtKind::Let(binding) => assert_eq!(binding.mutable, expected, "{source:?}"),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn assignment_and_loops() {
    for source in [
        "x = 1",
        "x =\n 1 + 2",
        "while a { x = 1 }",
        "while a\n{\n break\n continue\n}",
    ] {
        assert_eq!(ok(source).len(), 1, "{source:?}");
    }
}

#[test]
fn malformed_assignment_and_loops() {
    for (source, message) in [
        ("const mut x = 1", "cannot be 'mut'"),
        ("let mut = 1", "expected a name"),
        ("let mut mut x = 1", "expected a name"),
        ("let while = 1", "expected a name"),
        ("a.b = 1", "only a variable"),
        ("f() = 1", "only a variable"),
        ("(x) = 1", "only a variable"),
        ("x + 1 = 2", "only a variable"),
        ("x\n= 1", "expected expression, got '='"),
        ("print x = 1", "expected end of statement"),
        ("x = y = 1", "expected end of statement"),
        ("if x = 1 {}", "expected '{'"),
        ("x =", "expected expression"),
        ("while {}", "expected expression"),
        ("while a", "expected '{'"),
        ("break 1", "expected end of statement"),
    ] {
        let found = first_error(source);
        assert!(found.contains(message), "{source:?}: {found}");
    }
}
