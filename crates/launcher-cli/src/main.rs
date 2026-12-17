use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use launcher_core::apk;
use launcher_core::compat::{self, Selection};
use launcher_core::endpoints::Endpoints;
use launcher_core::http::Http;
use launcher_core::keychain::{self, Backend};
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
    /// Android APK files.
    #[command(subcommand)]
    Apk(ApkCommand),
    /// The Google account bmac downloads game versions with. Its items live only in the login keychain.
    #[command(subcommand)]
    Google(GoogleCommand),
}

#[derive(Subcommand)]
enum GoogleCommand {
    /// Print "signed in" or "not signed in". Never prints a token.
    Status,
    /// Delete every Google item bmac keeps in the Keychain. Exits 0 when there is nothing to delete.
    SignOut,
}

#[derive(Subcommand)]
enum ApkCommand {
    /// Print package, versionCode, versionName and split from the APK's binary AndroidManifest.xml, one
    /// tab-separated name and value per line. A value the APK does not have prints as "-".
    Info {
        /// The APK file.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum VersionsCommand {
    /// List the game versions in upstream's arm64 versiondb, newest first: name, version code, beta or
    /// release, and in-range or out-of-range for the game versions upstream supports on macOS arm64.
    /// Without --all, only releases in that range.
    Remote {
        /// Print a JSON array of {"name", "code", "beta", "runs_on_this_mac"} objects instead of lines.
        #[arg(long)]
        json: bool,
        /// List betas and versions outside the supported range too.
        #[arg(long)]
        all: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Version => {
            println!("{}", launcher_core::app_version());
            ExitCode::SUCCESS
        }
        Command::Versions(VersionsCommand::Remote { json, all }) => {
            let selection = if all {
                Selection::All
            } else {
                Selection::ReleasesForThisMac
            };
            versions_remote(json, selection)
        }
        Command::Apk(ApkCommand::Info { file }) => apk_info(&file),
        Command::Google(command) => google(command),
    }
}

fn google(command: GoogleCommand) -> ExitCode {
    let line = Backend::from_env().and_then(|backend| {
        let store = backend.open();
        match command {
            GoogleCommand::Status => keychain::signed_in(&*store).map(|signed_in| {
                if signed_in {
                    "signed in"
                } else {
                    "not signed in"
                }
            }),
            GoogleCommand::SignOut => keychain::sign_out(&*store).map(|deleted| {
                if deleted == 0 {
                    "nothing to delete"
                } else {
                    "signed out"
                }
            }),
        }
    });
    match line {
        Ok(line) => write_stdout(&format!("{line}\n")),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn apk_info(file: &Path) -> ExitCode {
    match apk::read_info(file) {
        Ok(info) => write_stdout(&format!("{info}\n")),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn versions_remote(json: bool, selection: Selection) -> ExitCode {
    let versions = match versiondb::fetch_remote(&Http::new(), &Endpoints::from_env()) {
        Ok(versions) => compat::select(versions, selection),
        Err(error) => {
            eprintln!("bmac: {error}");
            return ExitCode::FAILURE;
        }
    };
    if versions.is_empty() && selection == Selection::ReleasesForThisMac {
        eprintln!("bmac: no release in the list runs on this Mac; --all lists every version");
    }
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
    let range = if version.runs_on_this_mac() {
        "in-range"
    } else {
        "out-of-range"
    };
    format!(
        "{}\t{}\t{channel}\t{range}\n",
        version.name(),
        version.code()
    )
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
