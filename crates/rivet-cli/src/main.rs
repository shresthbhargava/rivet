/// Rivet CLI — entry point for the Rivet AI-native programming language.

use clap::{Parser, Subcommand};


#[derive(Parser, Debug)]
#[command(name = "rivet", version, about)]
struct Cli {
    
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
   
    Run {        
        file: String,
    },
    
    Check {
        file: String,
    },
    Version
}

impl Commands {
    #[allow(dead_code)]
    fn file_path(&self) -> &str {
        match self {
            Commands::Run { file } => file,
            Commands::Check { file } => file,
            Commands::Version=>"",
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Run { file } => {
            println!("rivet: running {}", file);
        }
        Commands::Check { file } => {
            println!("rivet: checking {}", file);
        }
        Commands::Version =>{
            println!("rivet 1.0.0");
        }
    }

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
            Commands::Version=>panic!("Expected Run, got Version"),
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
            Commands::Version=>panic!("Expected Check, got Version"),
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
        let cli=Cli::try_parse_from(["rivet", "version"]).expect("Failed to parse args");
        assert!(matches!(cli.command, Commands::Version));
    }
}