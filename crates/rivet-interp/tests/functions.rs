//! Rules for functions in `docs/semantics.md`: parse, check, run, compare.

use rivet_parser::{parse_source, Category, Diagnostic};
use rivet_sema::ir::Program;

fn compile(source: &str) -> Result<Program, Vec<Diagnostic>> {
    let tree = parse_source(source).unwrap_or_else(|e| panic!("{source:?} must parse: {e:?}"));
    rivet_sema::check(&tree)
}

fn execute(source: &str) -> (String, Result<(), Diagnostic>) {
    let program = compile(source).unwrap_or_else(|e| panic!("{source:?}: {e:?}"));
    let mut out = Vec::new();
    let result = rivet_interp::run(&program, &mut out);
    (String::from_utf8(out).unwrap(), result)
}

#[track_caller]
fn prints(source: &str, expected: &str) {
    let (out, result) = execute(source);
    assert_eq!(result, Ok(()), "{source:?}");
    assert_eq!(out, expected, "{source:?}");
}

/// The program is rejected with exactly one error, covering `at`.
#[track_caller]
fn rejects(source: &str, category: Category, at: &str, message: &str) -> Diagnostic {
    let mut diagnostics = compile(source).expect_err(source);
    assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:#?}");
    let d = diagnostics.remove(0);
    assert_eq!(d.category, category, "{source:?}: {d:?}");
    assert!(d.message.contains(message), "{source:?}: {}", d.message);
    assert_eq!(&source[d.span.start..d.span.end], at, "{source:?}");
    d
}

// --- execution ----------------------------------------------------------------

#[test]
fn parameters_results_and_locals() {
    prints(
        "fn sub(a: i32, b: i32) -> i32 {\n let d = a - b\n return d\n}\nprint sub(10, 3)",
        "7\n",
    );
    prints(
        "fn one() -> i32 { return 1 }\nprint one() + one() * 3",
        "4\n",
    );
}

#[test]
fn recursion_and_mutual_recursion() {
    prints(
        "fn fact(n: i32) -> i32 {\n if n <= 1 { return 1 }\n return n * fact(n - 1)\n}\n\
         print fact(5)",
        "120\n",
    );
    prints(
        "fn fib(n: i32) -> i32 {\n if n < 2 { return n }\n return fib(n - 1) + fib(n - 2)\n}\n\
         print fib(15)",
        "610\n",
    );
    prints(
        "print even(10)\n\
         fn even(n: i32) -> bool { if n == 0 { return true } else { return odd(n - 1) } }\n\
         fn odd(n: i32) -> bool { if n == 0 { return false } else { return even(n - 1) } }",
        "true\n",
    );
}

#[test]
fn arguments_are_evaluated_left_to_right() {
    prints(
        "fn show(n: i32) -> i32 {\n print n\n return n\n}\n\
         fn sub(a: i32, b: i32) -> i32 { return a - b }\n\
         print sub(show(5), show(2))",
        "5\n2\n3\n",
    );
}

#[test]
fn each_call_has_its_own_variables() {
    prints(
        "fn f(n: i32) {\n let here = n * 10\n if n > 0 { f(n - 1) }\n print here\n}\n\
         let here = 99\nf(2)\nprint here",
        "0\n10\n20\n99\n",
    );
}

#[test]
fn unit_functions_and_bare_return() {
    prints(
        "fn f(stop: bool) {\n print 1\n if stop { return }\n print 2\n}\nf(true)\nf(false)",
        "1\n1\n2\n",
    );
    prints(
        "fn a() -> unit { print 1 }\nfn b() { return a() }\nb()",
        "1\n",
    );
}

#[test]
fn return_inside_nested_blocks_leaves_the_function() {
    prints(
        "fn f() -> string {\n if true {\n  if true { return \"in\" }\n }\n return \"out\"\n}\n\
         print f()",
        "in\n",
    );
}

#[test]
fn literals_follow_parameter_and_result_types() {
    prints(
        "fn big(a: i64) -> i64 { return a + 5000000000 }\nprint big(5000000000)",
        "10000000000\n",
    );
    prints(
        "fn big() -> i64 { return 5000000000 }\nprint big() + 1\nprint 1 + big()",
        "5000000001\n5000000001\n",
    );
}

// --- static rules -------------------------------------------------------------

#[test]
fn argument_count_and_types() {
    let f = "fn f(a: i32) {}\n";
    rejects(
        &format!("{f}f()"),
        Category::Type,
        "f()",
        "takes 1 argument, found 0",
    );
    rejects(&format!("{f}f(1, 2)"), Category::Type, "f(1, 2)", "found 2");
    rejects(
        &format!("{f}f(true)"),
        Category::Type,
        "true",
        "expected i32, found bool",
    );
}

#[test]
fn unknown_and_misused_names() {
    rejects(
        "nope()",
        Category::Name,
        "nope",
        "cannot find function 'nope'",
    );
    rejects(
        "let x = 1\nx()",
        Category::Name,
        "x",
        "'x' is not a function",
    );
    let d = rejects(
        "fn f() {}\nprint f",
        Category::Name,
        "f",
        "'f' is a function",
    );
    assert_eq!(d.help.as_deref(), Some("call it with f(...)"));
}

#[test]
fn functions_cannot_see_outside_variables() {
    let d = rejects(
        "let limit = 1\nfn f() { print limit }",
        Category::Name,
        "limit",
        "cannot find name",
    );
    assert!(d.help.unwrap().contains("pass a parameter"));
}

#[test]
fn names_cannot_clash() {
    for source in [
        "fn f() {}\nfn f() {}",
        "fn f() {}\nlet f = 1",
        "let f = 1\nfn f() {}",
        "fn f() {}\nfn g(f: i32) {}",
        "fn g(a: i32, a: i32) {}",
        "fn g(a: i32) { let a = 1 }",
    ] {
        let diagnostics = compile(source).expect_err(source);
        assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].category, Category::Name, "{source:?}");
    }
    // An inner block may still shadow a parameter.
    prints(
        "fn f(a: i32) { if true { let a = 2\n print a } }\nf(1)",
        "2\n",
    );
}

#[test]
fn duplicate_functions_do_not_cascade() {
    let diagnostics = compile("fn f() {}\nfn f(a: i32) -> i32 { return a }").unwrap_err();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
}

#[test]
fn functions_are_top_level_only() {
    for source in ["if true { fn g() {} }", "fn f() { fn g() {} }"] {
        rejects(source, Category::Name, "g", "top level");
    }
}

#[test]
fn return_rules() {
    rejects("return", Category::Type, "return", "outside a function");
    rejects("return 1", Category::Type, "return 1", "outside a function");
    rejects(
        "fn f() -> i32 { return }",
        Category::Type,
        "return",
        "must return i32",
    );
    rejects(
        "fn f() { return 1 }",
        Category::Type,
        "1",
        "expected unit, found i32",
    );
    rejects(
        "fn f() -> i32 { return true }",
        Category::Type,
        "true",
        "expected i32, found bool",
    );
}

#[test]
fn every_path_must_return() {
    for source in [
        "fn f() -> i32 {}",
        "fn f() -> i32 { print 1 }",
        "fn f() -> i32 { if true { return 1 } }",
        "fn f() -> i32 { if true { return 1 } else { print 2 } }",
    ] {
        rejects(source, Category::Type, "f", "every path");
    }
    prints(
        "fn f(b: bool) -> i32 { if b { return 1 } else { return 2 } }\nprint f(false)",
        "2\n",
    );
}

#[test]
fn unit_has_no_value() {
    let f = "fn f() {}\n";
    for statement in ["print f()", "let x = f()"] {
        rejects(
            &format!("{f}{statement}"),
            Category::Type,
            "f()",
            "no value",
        );
    }
    rejects(
        &format!("{f}print f() == f()"),
        Category::Type,
        "f() == f()",
        "does not work on unit",
    );
    rejects(
        "fn g(a: unit) {}",
        Category::Type,
        "unit",
        "can only be a return type",
    );
}

#[test]
fn errors_are_reported_in_source_order() {
    let diagnostics = compile("print a\nfn f(x: Foo) { print b }\nprint c").unwrap_err();
    let starts: Vec<_> = diagnostics.iter().map(|d| d.span.start).collect();
    assert_eq!(diagnostics.len(), 4);
    assert!(starts.windows(2).all(|w| w[0] < w[1]), "{starts:?}");
}

// --- limits -------------------------------------------------------------------

fn countdown(from: usize) -> String {
    format!("fn down(n: i32) {{\n if n > 0 {{ down(n - 1) }}\n}}\ndown({from})\nprint 1")
}

#[test]
fn call_depth_limit_is_exact() {
    // `down(n)` makes n + 1 nested calls.
    prints(&countdown(rivet_interp::MAX_CALL_DEPTH - 1), "1\n");
    let (out, result) = execute(&countdown(rivet_interp::MAX_CALL_DEPTH));
    let error = result.unwrap_err();
    assert_eq!(error.category, Category::Runtime);
    assert_eq!(error.message, "call depth exceeded (limit 10000)");
    assert_eq!(out, "");
}

#[test]
fn endless_recursion_is_an_error_even_on_a_small_stack() {
    // The machine keeps its own call stack, so 256 KiB of host stack is plenty.
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let program = compile("fn f() { f() }\nf()").unwrap();
            let error = rivet_interp::run(&program, &mut Vec::new()).unwrap_err();
            assert!(error.message.contains("call depth exceeded"));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn total_stack_size_is_limited() {
    let locals: String = (0..200).map(|i| format!(" let v{i} = {i}\n")).collect();
    let (_, result) = execute(&format!("fn f() {{\n{locals} f()\n}}\nf()"));
    assert!(result.unwrap_err().message.contains("stack size exceeded"));
}

#[test]
fn a_budget_stops_exponential_recursion() {
    let program = compile("fn f(n: i32) { if n > 0 { f(n - 1)\n f(n - 1) } }\nf(60)").unwrap();
    let error = rivet_interp::run_with_budget(&program, &mut Vec::new(), 10_000).unwrap_err();
    assert_eq!(error.message, "step budget exhausted (limit 10000)");
}
