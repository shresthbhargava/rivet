//! One test per rule in `docs/semantics.md`: parse, check, run, compare.

use std::io;

use rivet_parser::{parse_source, Category, Diagnostic, SourceFile, MAX_DIAGNOSTICS};

fn compile(source: &str) -> Result<rivet_sema::ir::Program, Vec<Diagnostic>> {
    let tree = parse_source(source).unwrap_or_else(|e| panic!("{source:?} must parse: {e:?}"));
    rivet_sema::check(&tree)
}

/// Runs a program that must pass checking. Returns its output and result.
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
fn rejects(source: &str, category: Category, at: &str, message: &str) {
    let diagnostics = compile(source).expect_err(source);
    assert_eq!(diagnostics.len(), 1, "{source:?}: {diagnostics:#?}");
    let d = &diagnostics[0];
    assert_eq!(d.category, category, "{source:?}: {d:?}");
    assert!(d.message.contains(message), "{source:?}: {}", d.message);
    assert_eq!(&source[d.span.start..d.span.end], at, "{source:?}");
}

#[track_caller]
fn fails_at_runtime(source: &str, at: &str, message: &str) {
    let (_, result) = execute(source);
    let d = result.expect_err(source);
    assert_eq!(d.category, Category::Runtime);
    assert!(d.message.contains(message), "{source:?}: {}", d.message);
    assert_eq!(&source[d.span.start..d.span.end], at, "{source:?}");
    // The diagnostic renders against its source.
    assert!(d
        .render(&SourceFile::new("t", source))
        .starts_with("error[runtime]"));
}

// --- values and operators -----------------------------------------------------

#[test]
fn empty_program() {
    prints("", "");
}

#[test]
fn printing_each_type() {
    prints(
        "print 42\nprint -7\nprint true\nprint false\nprint \"a\\tb é\"",
        "42\n-7\ntrue\nfalse\na\tb é\n",
    );
}

#[test]
fn arithmetic_and_precedence() {
    prints("print 2 + 3 * 4", "14\n");
    prints("print (2 + 3) * 4", "20\n");
    prints("print 10 - 3 - 2", "5\n");
    prints("print -2 * 3", "-6\n");
    prints("print - - 5", "5\n");
    prints("print 7 / 2\nprint -7 / 2", "3\n-3\n");
}

#[test]
fn comparisons() {
    prints(
        "print 1 < 2\nprint 2 <= 1\nprint 2 > 1\nprint 1 >= 1\nprint 1 == 1\nprint 1 != 1",
        "true\nfalse\ntrue\ntrue\ntrue\nfalse\n",
    );
    prints("print \"a\" == \"a\"\nprint true != false", "true\ntrue\n");
    prints("print (1 < 2) == true", "true\n");
}

// --- names and scope ----------------------------------------------------------

#[test]
fn bindings_and_branches() {
    prints(
        "let x: i32 = 10\nconst y = x * 2\nif y > 15 {\n print \"big\"\n} else {\n print \"small\"\n}",
        "big\n",
    );
    prints("if false { print 1 }\nprint 2", "2\n");
}

#[test]
fn inner_scopes_shadow_and_end() {
    prints(
        "let x = 1\nif true {\n let x = x + 10\n print x\n}\nprint x",
        "11\n1\n",
    );
    prints(
        "let x = 1\nif true {\n let x = \"s\"\n print x\n}\nprint x",
        "s\n1\n",
    );
    rejects(
        "if true { let y = 1 }\nprint y",
        Category::Name,
        "y",
        "cannot find",
    );
}

#[test]
fn name_errors() {
    rejects(
        "print nope",
        Category::Name,
        "nope",
        "cannot find name 'nope'",
    );
    rejects("let x = x", Category::Name, "x", "cannot find name");
    rejects(
        "print x\nlet x = 1",
        Category::Name,
        "x",
        "cannot find name",
    );
    let source = "let a = 1\nconst a = 2";
    let diagnostics = compile(source).unwrap_err();
    assert_eq!(diagnostics.len(), 1);
    assert!(diagnostics[0].message.contains("already declared"));
    assert_eq!(diagnostics[0].span.start, source.rfind('a').unwrap());
}

// --- types --------------------------------------------------------------------

#[test]
fn literals_take_the_type_of_their_context() {
    prints(
        "let a: i64 = 5000000000\nlet b = a + 1\nprint b",
        "5000000001\n",
    );
    prints("let a: i64 = 1\nprint 5000000000 + a", "5000000001\n");
    prints("let a: i64 = 1\nprint a < 5000000000", "true\n");
    prints(
        "let a: i64 = 2000000000 + 2000000000\nprint a",
        "4000000000\n",
    );
    prints("let a = -2147483648\nprint a", "-2147483648\n");
    prints(
        "let a: i64 = -9223372036854775807\nprint a",
        "-9223372036854775807\n",
    );
}

#[test]
fn literals_that_do_not_fit() {
    rejects(
        "let a = 2147483648",
        Category::Type,
        "2147483648",
        "does not fit in i32",
    );
    rejects(
        "let a: i32 = -2147483649",
        Category::Type,
        "-2147483649",
        "does not fit in i32",
    );
}

#[test]
fn there_are_no_implicit_conversions() {
    rejects(
        "let a: i32 = 1\nlet b: i64 = a",
        Category::Type,
        "a",
        "expected i64, found i32",
    );
    rejects(
        "let a: i32 = 1\nlet b: i64 = 2\nprint a + b",
        Category::Type,
        "b",
        "expected i32, found i64",
    );
    rejects(
        "let a: bool = 1",
        Category::Type,
        "1",
        "expected bool, found i32",
    );
    rejects(
        "print 1 == \"1\"",
        Category::Type,
        "1",
        "expected string, found i32",
    );
}

#[test]
fn operator_type_errors() {
    rejects(
        "print \"a\" + \"b\"",
        Category::Type,
        "\"a\" + \"b\"",
        "'+' does not work on string",
    );
    rejects(
        "print 1 < 2 < 3",
        Category::Type,
        "1 < 2 < 3",
        "'<' does not work on bool",
    );
    rejects(
        "print -true",
        Category::Type,
        "-true",
        "'-' works on integers",
    );
    rejects("if 1 {}", Category::Type, "1", "expected bool, found i32");
}

#[test]
fn unsupported_types_and_members() {
    rejects("let a: f64 = 1", Category::Type, "f64", "not supported yet");
    rejects(
        "let a: Foo = 1",
        Category::Type,
        "Foo",
        "unknown type 'Foo'",
    );
    rejects(
        "let a: unit = 1",
        Category::Type,
        "unit",
        "can only be a return type",
    );
    rejects("let a = 1\nprint a.b", Category::Type, "b", "field 'b'");
}

#[test]
fn one_mistake_gives_one_diagnostic() {
    // Later uses of a wrongly declared name stay quiet.
    rejects(
        "let a = nope\nprint a + 1\nprint a",
        Category::Name,
        "nope",
        "cannot find",
    );
    rejects(
        "let a: Foo = 1\nprint a + 1",
        Category::Type,
        "Foo",
        "unknown type",
    );
}

#[test]
fn all_independent_errors_are_reported_and_capped() {
    assert_eq!(compile("print a\nif 1 { print b }").unwrap_err().len(), 3);
    assert_eq!(
        compile(&"print a\n".repeat(500)).unwrap_err().len(),
        MAX_DIAGNOSTICS
    );
}

#[test]
fn errors_in_untaken_branches_are_still_errors() {
    rejects(
        "if false { print nope }",
        Category::Name,
        "nope",
        "cannot find",
    );
}

// --- runtime errors -----------------------------------------------------------

#[test]
fn overflow_stops_the_program() {
    fails_at_runtime(
        "print 2147483647 + 1",
        "2147483647 + 1",
        "i32 overflow in addition",
    );
    fails_at_runtime("print -2147483648 - 1", "-2147483648 - 1", "subtraction");
    fails_at_runtime("print 65536 * 65536", "65536 * 65536", "multiplication");
    fails_at_runtime("print -2147483648 / -1", "-2147483648 / -1", "division");
    fails_at_runtime("print - -2147483648", "- -2147483648", "negation");
    fails_at_runtime(
        "let a: i64 = 9223372036854775807\nprint a + 1",
        "a + 1",
        "i64 overflow",
    );
    fails_at_runtime(
        "let a: i64 = -9223372036854775807 - 1\nprint a / -1",
        "a / -1",
        "i64 overflow",
    );
}

#[test]
fn division_by_zero() {
    fails_at_runtime("print 1 / 0", "1 / 0", "division by zero");
}

#[test]
fn output_before_a_runtime_error_remains() {
    let (out, result) = execute("print 1\nprint 1 / 0\nprint 2");
    assert_eq!(out, "1\n");
    assert!(result.is_err());
}

#[test]
fn untaken_branches_do_not_run() {
    prints("if false { print 1 / 0 }", "");
}

#[test]
fn a_failing_output_is_an_error_not_a_panic() {
    struct Broken;
    impl io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let program = compile("print 1").unwrap();
    let error = rivet_interp::run(&program, &mut Broken).unwrap_err();
    assert!(error.message.contains("could not write output"));
}

// --- limits -------------------------------------------------------------------

#[test]
fn the_deepest_accepted_programs_check_and_run() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let sum = format!("1{}", "+1".repeat(512));
            let wrapped = format!("print {}{sum}{}", "(".repeat(128), ")".repeat(128));
            prints(&wrapped, "513\n");
            let blocks = format!("{}print {sum}{}", "if true {".repeat(128), "}".repeat(128));
            prints(&blocks, "513\n");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn remainder_overflow_is_an_error_for_i32() {
    fails_at_runtime(
        "print -2147483648 % -1",
        "-2147483648 % -1",
        "i32 overflow in remainder",
    );
}

#[test]
fn remainder() {
    prints(
        "print 7 % 2\nprint -7 % 2\nprint 7 % -2\nprint 1 + 7 % 4 * 2",
        "1\n-1\n1\n7\n",
    );
    prints("let a: i64 = 5000000001\nprint a % 2", "1\n");
    fails_at_runtime("print 5 % 0", "5 % 0", "remainder by zero");
    fails_at_runtime(
        "let a: i64 = -9223372036854775807 - 1\nprint a % -1",
        "a % -1",
        "i64 overflow in remainder",
    );
    rejects(
        "print true % false",
        Category::Type,
        "true % false",
        "'%' does not work on bool",
    );
}
