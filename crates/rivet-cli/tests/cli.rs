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
    assert!(stdout(&out).contains("syntax OK"));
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
    assert_rejected(&out, "lex_error.rivet:2:5: error: unexpected character '@'");
}

#[test]
fn check_reports_parse_errors_with_position() {
    let out = check("parse_error.rivet", b"let = 2\n");
    assert_rejected(&out, "parse_error.rivet:1:5: error:");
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

#[test]
fn run_fails_instead_of_pretending_to_execute() {
    let path = source_file("run.rivet", b"print 1\n");
    let out = rivet(&["run", path.to_str().unwrap()]);
    assert_rejected(&out, "not implemented");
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
