//! End-to-end tests: run the real `rivet` binary and inspect exit codes and output.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn rivet(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rivet"))
        .args(args)
        .output()
        .expect("failed to start the rivet binary")
}

/// Writes a source file under Cargo's per-target temp dir. `name` must be unique per test.
fn source_file(name: &str, contents: &[u8]) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, contents).expect("failed to write test source");
    path
}

fn check(name: &str, contents: &[u8]) -> Output {
    let path = source_file(name, contents);
    rivet(&["check", path.to_str().expect("temp path is not UTF-8")])
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn assert_rejected(out: &Output, expected: &str) {
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(out));
    assert_eq!(stdout(out), "", "a failed command must not report success");
    assert!(stderr(out).contains(expected), "stderr: {}", stderr(out));
}

#[test]
fn check_accepts_valid_source() {
    let out = check("valid.rivet", b"let x = 10\nprint x\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(stdout(&out).contains(": OK"));
    assert_eq!(stderr(&out), "");
}

#[test]
fn check_accepts_an_empty_file() {
    let out = check("empty.rivet", b"");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
}

#[test]
fn check_reports_lex_errors_with_position() {
    let out = check("lex_error.rivet", b"print 1\nlet @ = 2\n");
    assert_rejected(&out, "error[lexical]: unexpected character '@'");
    assert!(stderr(&out).contains("lex_error.rivet:2:5"));
    assert!(stderr(&out).contains("error: 1 error found"));
}

#[test]
fn check_shows_the_source_line_for_parse_errors() {
    let out = check("parse_error.rivet", b"let = 2\n");
    assert_rejected(&out, "error[syntax]: expected a name, got '='");
    let text = stderr(&out);
    assert!(text.contains("parse_error.rivet:1:5"), "{text}");
    assert!(text.contains("1 | let = 2\n  |     ^\n"), "{text}");
}

#[test]
fn check_reports_several_errors() {
    let out = check("several.rivet", b"let = 1\nprint )\nfoo 1\n");
    assert_rejected(&out, "error: 3 errors found");
    for position in [
        "several.rivet:1:5",
        "several.rivet:2:7",
        "several.rivet:3:5",
    ] {
        assert!(stderr(&out).contains(position), "{}", stderr(&out));
    }
}

#[test]
fn check_says_when_it_stopped_reporting() {
    let out = check("many.rivet", "let = 1\n".repeat(500).as_bytes());
    assert_rejected(&out, "error: stopped after 100 errors");
}

#[test]
fn check_rejects_a_missing_file() {
    let out = rivet(&["check", "definitely_missing.rivet"]);
    assert_rejected(&out, "cannot read 'definitely_missing.rivet'");
}

#[test]
fn check_rejects_a_file_that_is_not_utf8() {
    let out = check("not_utf8.rivet", &[b'p', 0xff, 0xfe]);
    assert_rejected(&out, "cannot read");
}

fn run(name: &str, contents: &[u8]) -> Output {
    let path = source_file(name, contents);
    rivet(&["run", path.to_str().expect("temp path is not UTF-8")])
}

#[test]
fn run_executes_a_program() {
    let out = run("hello.rivet", b"let x = 6\nprint x * 7\n");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "42\n");
    assert_eq!(stderr(&out), "");
}

#[test]
fn run_executes_nothing_if_the_program_does_not_check() {
    let out = run("untyped.rivet", b"print 1\nprint nope\n");
    assert_rejected(&out, "error[name]: cannot find name 'nope'");
}

#[test]
fn run_reports_runtime_errors_after_earlier_output() {
    let out = run("divide.rivet", b"print 1\nprint 1 / 0\n");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "1\n");
    assert!(stderr(&out).contains("error[runtime]: division by zero"));
    assert!(stderr(&out).contains("divide.rivet:2:7"));
}

#[test]
fn check_reports_type_errors_without_running() {
    let out = check("types.rivet", b"print 1\nif 2 {}\n");
    assert_rejected(&out, "error[type]: expected bool, found i32");
}

#[test]
fn run_handles_the_deepest_accepted_program() {
    let source = format!(
        "{}print 1{}{}",
        "if true {".repeat(128),
        "+1".repeat(512),
        "}".repeat(128)
    );
    let out = run("deepest.rivet", source.as_bytes());
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "513\n");
}

#[test]
fn version_subcommand_matches_version_flag() {
    let sub = rivet(&["version"]);
    let flag = rivet(&["--version"]);
    assert_eq!(sub.status.code(), Some(0));
    assert_eq!(stdout(&sub), stdout(&flag));
}

#[test]
fn usage_errors_exit_with_code_2() {
    assert_eq!(rivet(&["check"]).status.code(), Some(2));
}

#[test]
fn the_example_program_runs() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/hello.rivet");
    let out = rivet(&["run", path]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "hello\n");
}

#[test]
fn run_handles_the_deepest_accepted_calls() {
    let source = format!(
        "fn f(n: i32) -> i32 {{ return n }}\nprint {}7{}\n",
        "f(".repeat(128),
        ")".repeat(128)
    );
    let out = run("deep_calls.rivet", source.as_bytes());
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "7\n");
}

#[test]
fn the_function_example_runs() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/functions.rivet"
    );
    let out = rivet(&["run", path]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "120\n610\n");
}

#[test]
fn the_loop_example_runs() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/loops.rivet");
    let out = rivet(&["run", path]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "2\n3\n5\n7\n11\n13\n17\n19\n23\n29\n");
}

#[test]
fn run_stops_when_the_step_budget_is_used_up() {
    let path = source_file("forever.rivet", b"print 1\nwhile true {}\n");
    let path = path.to_str().expect("temp path is not UTF-8");
    let out = rivet(&["run", "--max-steps", "1000", path]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "1\n");
    assert!(
        stderr(&out).contains("error[runtime]: step budget exhausted (limit 1000)"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn run_rejects_a_bad_step_budget() {
    for value in ["-1", "many", "99999999999999999999"] {
        let out = rivet(&["run", &format!("--max-steps={value}"), "x.rivet"]);
        assert_eq!(out.status.code(), Some(2), "{value}");
    }
}
