use std::io::{self, Write};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use launcher_core::endpoints::Endpoints;
use launcher_core::http::Http;
use launcher_core::versiondb::{self, RemoteVersion};

#[derive(Parser)]
#[command(name = "bmac", version = launcher_core::app_version(), about = "Mac launcher for Minecraft Bedrock")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the launcher version.
    Version,
    /// Game versions.
    #[command(subcommand)]
    Versions(VersionsCommand),
}

#[derive(Subcommand)]
enum VersionsCommand {
    /// List the arm64 game versions in upstream's versiondb: name, version code, beta or release.
    Remote {
        /// Print a JSON array of {"name", "code", "beta"} objects instead of lines.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Version => {
            println!("{}", launcher_core::app_version());
            ExitCode::SUCCESS
        }
        Command::Versions(VersionsCommand::Remote { json }) => versions_remote(json),
    }
}

fn versions_remote(json: bool) -> ExitCode {
    let versions = match versiondb::fetch_remote(&Http::new(), &Endpoints::from_env()) {
        Ok(versions) => versions,
        Err(error) => {
            eprintln!("bmac: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = if json {
        match serde_json::to_string(&versions) {
            Ok(text) => text + "\n",
            Err(error) => {
                eprintln!("bmac: could not write JSON: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        versions.iter().map(version_line).collect()
    };
    write_stdout(&text)
}

fn version_line(version: &RemoteVersion) -> String {
    let channel = if version.beta() { "beta" } else { "release" };
    format!("{}\t{}\t{channel}\n", version.name(), version.code())
}

/// Writes to stdout, treating a reader that stops early (`| head`) as success rather than a panic.
fn write_stdout(text: &str) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bmac: could not write output: {error}");
            ExitCode::FAILURE
        }
    }
}
