//! Rivet CLI — entry point for the Rivet AI-native programming language.
//!
//! Exit codes: 0 success, 1 the command failed, 2 invalid command line.

use std::fs;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rivet_parser::{parse_source, Diagnostic, SourceFile, MAX_DIAGNOSTICS};
use rivet_sema::ir::Program;

#[derive(Parser, Debug)]
#[command(name = "rivet", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Check a program, then execute it
    Run {
        file: String,
        /// Stop after this many function calls and loop passes
        #[arg(long, value_name = "N")]
        max_steps: Option<u64>,
    },

    /// Check a source file for syntax, name and type errors
    Check { file: String },

    /// Print the version
    Version,
}

impl Commands {
    #[allow(dead_code)]
    fn file_path(&self) -> &str {
        match self {
            Commands::Run { file, .. } => file,
            Commands::Check { file } => file,
            Commands::Version => "",
        }
    }
}

/// Stack for the whole run. The front end recurses once per nesting level, and a
/// debug build needs about 9 KB per block level, so the 1 MiB default of the
/// main thread is too small for the 128-level limit.
const STACK_BYTES: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(run)
        .expect("failed to start the main thread")
        .join()
        .unwrap_or(ExitCode::FAILURE)
}

fn run() -> ExitCode {
    let outcome = match Cli::parse().command {
        Commands::Run { file, max_steps } => run_file(&file, max_steps),
        Commands::Check { file } => compile(&file).map(|_| println!("{file}: OK")),
        Commands::Version => {
            println!("rivet {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprint!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// Reads, parses and checks one file. On failure returns the text to print.
fn compile(path: &str) -> Result<(SourceFile, Program), String> {
    let source =
        fs::read_to_string(path).map_err(|e| format!("error: cannot read '{path}': {e}\n"))?;
    let file = SourceFile::new(path, source);

    let program = parse_source(file.text())
        .and_then(|tree| rivet_sema::check(&tree))
        .map_err(|diagnostics| report(&file, &diagnostics))?;
    Ok((file, program))
}

fn run_file(path: &str, max_steps: Option<u64>) -> Result<(), String> {
    let (file, program) = compile(path)?;
    let out = &mut std::io::stdout().lock();
    match max_steps {
        Some(limit) => rivet_interp::run_with_budget(&program, out, limit),
        None => rivet_interp::run(&program, out),
    }
    .map_err(|diagnostic| diagnostic.render(&file))
}

/// Every diagnostic, followed by a count.
fn report(file: &SourceFile, diagnostics: &[Diagnostic]) -> String {
    let mut out = String::new();
    for diagnostic in diagnostics {
        out.push_str(&diagnostic.render(file));
        out.push('\n');
    }
    let count = diagnostics.len();
    out.push_str(&match count {
        1 => String::from("error: 1 error found\n"),
        MAX_DIAGNOSTICS => format!("error: stopped after {count} errors\n"),
        _ => format!("error: {count} errors found\n"),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_run_command_parses() {
        let cli = Cli::try_parse_from(["rivet", "run", "program.rivet"]);
        assert!(cli.is_ok());

        let cli = cli.unwrap();
        match cli.command {
            Commands::Run { file, max_steps } => {
                assert_eq!(file, "program.rivet");
                assert_eq!(max_steps, None);
            }
            Commands::Check { .. } => panic!("Expected Run command, got Check"),
            Commands::Version => panic!("Expected Run, got Version"),
        }
    }

    #[test]
    fn test_check_command_parses() {
        let cli = Cli::try_parse_from(["rivet", "check", "program.rivet"]);
        assert!(cli.is_ok());

        let cli = cli.unwrap();
        match cli.command {
            Commands::Check { file } => {
                assert_eq!(file, "program.rivet");
            }
            Commands::Run { .. } => panic!("Expected Check command, got Run"),
            Commands::Version => panic!("Expected Check, got Version"),
        }
    }

    #[test]
    fn test_file_path_method() {
        let run = Commands::Run {
            file: String::from("test.rivet"),
            max_steps: None,
        };
        assert_eq!(run.file_path(), "test.rivet");

        let check = Commands::Check {
            file: String::from("test.rivet"),
        };
        assert_eq!(check.file_path(), "test.rivet");
    }

    #[test]
    fn test_no_command_fails() {
        let cli = Cli::try_parse_from(["rivet"]);
        assert!(cli.is_err());
    }

    #[test]
    fn test_unknown_command_fails() {
        let cli = Cli::try_parse_from(["rivet", "fly", "moon.rivet"]);
        assert!(cli.is_err());
    }

    #[test]
    fn test_version_subcommand() {
        let cli = Cli::try_parse_from(["rivet", "version"]).expect("Failed to parse args");
        assert!(matches!(cli.command, Commands::Version));
    }
}
