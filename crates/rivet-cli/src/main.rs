//! Rivet CLI — entry point for the Rivet AI-native programming language.
//!
//! Exit codes: 0 success, 1 the command failed, 2 invalid command line.

use std::fs;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rivet_lexer::Lexer;
use rivet_parser::Parser as SourceParser;

#[derive(Parser, Debug)]
#[command(name = "rivet", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Execute a program (not implemented yet)
    Run { file: String },

    /// Check a source file for lexical and syntax errors
    Check { file: String },

    /// Print the version
    Version,
}

impl Commands {
    #[allow(dead_code)]
    fn file_path(&self) -> &str {
        match self {
            Commands::Run { file } => file,
            Commands::Check { file } => file,
            Commands::Version => "",
        }
    }
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Commands::Run { file } => {
            eprintln!(
                "error: cannot run '{file}': `rivet run` is not implemented yet                  (Rivet has no interpreter; `rivet check` verifies syntax)"
            );
            ExitCode::FAILURE
        }
        Commands::Check { file } => match check_file(&file) {
            Ok(()) => {
                println!("{file}: syntax OK");
                ExitCode::SUCCESS
            }
            Err(diagnostic) => {
                eprintln!("{diagnostic}");
                ExitCode::FAILURE
            }
        },
        Commands::Version => {
            println!("rivet {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
    }
}

/// Reads, tokenizes and parses one file. This checks syntax only: there is no
/// name resolution or type checking yet.
fn check_file(path: &str) -> Result<(), String> {
    let source =
        fs::read_to_string(path).map_err(|e| format!("error: cannot read '{path}': {e}"))?;

    let tokens = Lexer::new(&source)
        .tokenize()
        .map_err(|e| format!("{path}:{}:{}: error: {}", e.line, e.column, e.message))?;

    SourceParser::new(tokens).parse().map_err(|e| {
        format!(
            "{path}:{}:{}: error: {}",
            e.span.line, e.span.column, e.message
        )
    })?;

    Ok(())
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
            Commands::Run { file } => {
                assert_eq!(file, "program.rivet");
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
