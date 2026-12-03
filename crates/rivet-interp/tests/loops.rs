//! Rules for assignment and loops in `docs/semantics.md`.

use rivet_parser::{parse_source, Category, Diagnostic};
use rivet_sema::ir::Program;

fn compile(source: &str) -> Result<Program, Vec<Diagnostic>> {
    let tree = parse_source(source).unwrap_or_else(|e| panic!("{source:?} must parse: {e:?}"));
    rivet_sema::check(&tree)
}

#[track_caller]
fn prints(source: &str, expected: &str) {
    let program = compile(source).unwrap_or_else(|e| panic!("{source:?}: {e:?}"));
    let mut out = Vec::new();
    // Bounded, so that a wrong jump fails the test instead of hanging it.
    let result = rivet_interp::run_with_budget(&program, &mut out, 50_000_000);
    assert_eq!(result, Ok(()), "{source:?}");
    assert_eq!(String::from_utf8(out).unwrap(), expected, "{source:?}");
}

/// The program is rejected with exactly one error, covering `at`.
#[track_caller]
fn rejects(source: &str, category: Category, at: &str, message: &str) {
    let diagnostics = compile(source).expect_err(source);
    assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:#?}");
    let d = &diagnostics[0];
    assert_eq!(d.category, category, "{source:?}: {d:?}");
    assert!(d.message.contains(message), "{source:?}: {}", d.message);
    assert_eq!(&source[d.span.start..d.span.end], at, "{source:?}");
}

#[test]
fn assignment_changes_the_variable() {
    prints("let mut x = 1\nx = x + 1\nprint x", "2\n");
    prints("let mut s = \"a\"\ns = \"b\"\nprint s", "b\n");
    prints(
        "let mut x: i64 = 0\nx = 5000000000\nprint x",
        "5000000000\n",
    );
    // A block changes the outer variable, unless it declares its own.
    prints("let mut x = 1\nif true { x = 2 }\nprint x", "2\n");
    prints(
        "let mut x = 1\nif true {\n let mut x = 5\n x = 6\n}\nprint x",
        "1\n",
    );
}

#[test]
fn only_let_mut_can_be_assigned() {
    for source in [
        "let x = 1\nx = 2",
        "const x = 1\nx = 2",
        "fn f(x: i32) { x = 2 }",
        // The innermost declaration decides.
        "let mut x = 1\nif true {\n let x = 1\n x = 2\n}",
    ] {
        rejects(source, Category::Type, "x", "cannot assign to 'x'");
    }
}

#[test]
fn assignment_errors() {
    rejects("y = 1", Category::Name, "y", "cannot find name 'y'");
    rejects("fn f() {}\nf = 1", Category::Name, "f", "is a function");
    rejects(
        "let mut x = 1\nx = true",
        Category::Type,
        "true",
        "expected i32, found bool",
    );
    rejects(
        "let mut x = 1\nfn f() { x = 2 }",
        Category::Name,
        "x",
        "cannot find name",
    );
    rejects(
        "fn f() {}\nlet mut x = 1\nx = f()",
        Category::Type,
        "f()",
        "expected i32, found unit",
    );
    // A wrongly declared variable does not cause more errors.
    rejects(
        "let mut x: Foo = 1\nx = 5000000000 + 1\nx = true",
        Category::Type,
        "Foo",
        "unknown type",
    );
}

#[test]
fn while_loops() {
    prints(
        "let mut i = 0\nwhile i < 3 {\n print i\n i = i + 1\n}\nprint 9",
        "0\n1\n2\n9\n",
    );
    prints("while false { print 1 }\nprint 2", "2\n");
}

#[test]
fn break_and_continue() {
    prints(
        "let mut n = 0\nwhile true {\n n = n + 1\n if n == 2 { continue }\n \
         if n == 4 { break }\n print n\n}\nprint n",
        "1\n3\n4\n",
    );
}

#[test]
fn nested_loops_use_the_nearest() {
    prints(
        "let mut i = 0\nwhile i < 3 {\n i = i + 1\n let mut j = 0\n while true {\n  \
         j = j + 1\n  if j > i { break }\n  if j == 1 { continue }\n  print i * 10 + j\n }\n \
         if i == 2 { continue }\n print i\n}",
        "1\n22\n32\n33\n3\n",
    );
}

#[test]
fn the_body_is_a_fresh_scope_each_pass() {
    prints(
        "let mut i = 0\nwhile i < 2 {\n let mut seen = 0\n seen = seen + 1\n print seen\n \
         i = i + 1\n}",
        "1\n1\n",
    );
    rejects(
        "while false { let y = 1 }\nprint y",
        Category::Name,
        "y",
        "cannot find",
    );
}

#[test]
fn return_leaves_loops_and_the_function() {
    prints(
        "fn first(limit: i32) -> i32 {\n let mut i = 0\n while true {\n  \
         if i * i > limit { return i }\n  i = i + 1\n }\n return 0\n}\nprint first(50)",
        "8\n",
    );
    // A loop never counts as returning.
    rejects(
        "fn f() -> i32 { while true { return 1 } }",
        Category::Type,
        "f",
        "every path",
    );
}

#[test]
fn loop_static_rules() {
    rejects("break", Category::Type, "break", "outside a loop");
    rejects(
        "if true { continue }",
        Category::Type,
        "continue",
        "outside a loop",
    );
    rejects(
        "while true { }\nfn f() { break }",
        Category::Type,
        "break",
        "outside a loop",
    );
    rejects(
        "while 1 {}",
        Category::Type,
        "1",
        "expected bool, found i32",
    );
}

#[test]
fn long_loops_do_not_grow_the_stack() {
    // Far more passes than the stack could hold if each left a value behind.
    prints(
        "fn one() -> i32 { return 1 }\nlet mut i = 0\nwhile i < 2000000 {\n one()\n i + 1\n \
         let step = one()\n i = i + step\n}\nprint i",
        "2000000\n",
    );
}

#[test]
fn an_endless_loop_stops_at_the_budget() {
    let program = compile("while true {}").unwrap();
    let error = rivet_interp::run_with_budget(&program, &mut Vec::new(), 10_000).unwrap_err();
    assert_eq!(error.message, "step budget exhausted (limit 10000)");
}
