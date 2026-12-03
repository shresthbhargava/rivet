//! The step budget rules in `docs/semantics.md`.

use rivet_parser::{parse_source, Category, Diagnostic};

fn execute(source: &str, max_steps: u64) -> (String, Result<(), Diagnostic>) {
    let program = rivet_sema::check(&parse_source(source).unwrap()).unwrap();
    let mut out = Vec::new();
    let result = rivet_interp::run_with_budget(&program, &mut out, max_steps);
    (String::from_utf8(out).unwrap(), result)
}

/// The program needs exactly `steps` steps: that many succeed, one fewer fails.
#[track_caller]
fn costs(source: &str, steps: u64) {
    assert_eq!(execute(source, steps).1, Ok(()), "{source:?}");
    if let Some(fewer) = steps.checked_sub(1) {
        let error = execute(source, fewer).1.expect_err(source);
        assert_eq!(error.category, Category::Runtime);
        assert_eq!(
            error.message,
            format!("step budget exhausted (limit {fewer})"),
            "{source:?}"
        );
    }
}

#[test]
fn straight_line_code_is_free() {
    costs("", 0);
    costs(
        "let x = 1 + 2 * 3\nif x > 1 { print x } else { print 0 }",
        0,
    );
}

#[test]
fn each_call_costs_one() {
    costs("fn f() {}\nf()", 1);
    costs("fn f() {}\nf()\nf()\nf()", 3);
    costs("fn f(n: i32) { if n > 0 { f(n - 1) } }\nf(4)", 5);
    // Declaring a function without calling it is free.
    costs("fn f() { f() }", 0);
}

#[test]
fn each_pass_through_a_loop_costs_one() {
    costs("while false {}", 0);
    costs("let mut i = 0\nwhile i < 5 { i = i + 1 }", 5);
    // `continue` and `break` end a pass that has already been charged.
    costs("let mut i = 0\nwhile i < 3 {\n i = i + 1\n continue\n}", 3);
    costs("while true { break }", 1);
    // Nested: 2 outer passes, each with 3 inner ones.
    costs(
        "let mut i = 0\nwhile i < 2 {\n i = i + 1\n let mut j = 0\n while j < 3 { j = j + 1 }\n}",
        8,
    );
}

#[test]
fn calls_and_passes_add_up() {
    // Two passes, each calling once in the condition and once in the body, plus
    // the final condition check's call.
    costs(
        "fn small(n: i32) -> bool { return n < 2 }\nfn noop() {}\n\
         let mut i = 0\nwhile small(i) {\n noop()\n i = i + 1\n}",
        7,
    );
}

#[test]
fn the_error_points_at_what_could_not_be_paid_for() {
    let source = "print 1\nwhile true {}\nprint 2";
    let (out, result) = execute(source, 3);
    let error = result.unwrap_err();
    assert_eq!(out, "1\n");
    assert_eq!(&source[error.span.start..error.span.end], "true");

    let source = "fn f() {}\nf()";
    let error = execute(source, 0).1.unwrap_err();
    assert_eq!(&source[error.span.start..error.span.end], "f()");
}
