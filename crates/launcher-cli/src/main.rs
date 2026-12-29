use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use launcher_core::apk::{self, signature, signature::SignatureError};
use launcher_core::compat::{self, Selection};
use launcher_core::content::{self, Added, ItemKind, Pack, World};
use launcher_core::endpoints::{Endpoints, Google};
use launcher_core::gamebundle;
use launcher_core::google::auth::Client;
use launcher_core::google::play::delivery::{self, DeliveryError};
use launcher_core::google::play::{self, Acceptance, TermsConsent, TermsState};
use launcher_core::google::{self as google_client, checkin};
use launcher_core::http::Http;
use launcher_core::install::{self, Event};
use launcher_core::installed;
use launcher_core::keychain::{self, Backend, Key, Secret, TokenStore};
use launcher_core::launch::{self, Crash, GameLog, InputSocket, Launch, Outcome};
use launcher_core::launch_files::{self, LaunchFiles, Sources};
use launcher_core::paths;
use launcher_core::profiles::{self, Profile, WindowSize};
use launcher_core::version_import;
use launcher_core::versiondb::{self, RemoteVersion, VersionDbError};
use signal_hook::consts::{SIGINT, SIGTERM};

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
    /// The launcher's profiles: an id, a name, a game version and a window size each. Lines are id, name and
    /// version (or "-" for none), tab-separated; "list --json" prints the window size too.
    #[command(subcommand)]
    Profiles(ProfilesCommand),
    /// What a profile's game data holds.
    #[command(subcommand)]
    Content(ContentCommand),
    /// Build or refresh the helper app the game runs from, named bmac with bmac's icon, in bmac's data folder, and
    /// print the path of the executable to start. Start that path directly, not through `open`, so DYLD_* and
    /// XDG_* reach the client.
    GameBundle {
        /// The engine build's client binary (mcpelauncher-client). Its neighbouring folders, such as
        /// ../Frameworks/mvk-angle, are found from its resolved path.
        #[arg(long)]
        client: PathBuf,
    },
    /// Start a profile's game on the pinned engine, in a window titled with the profile's name, and wait for it
    /// to exit. Prints "log: <path>" first, then the game's output line by line as it arrives. The log file holds
    /// the same output; a profile keeps its newest 10. Prints the game's pid on stderr once it starts. Ctrl+C or
    /// SIGTERM stops the game, killing it if it has not quit after 10 s, as does "bmac stop" from another terminal.
    /// Exits 0 when the player quits or the game is stopped; otherwise prints one "incompatible" or "crashed" line
    /// and exits non-zero. Before starting, refuses with the one reason the game cannot start, as --check prints
    /// it: bmac runs one game at a time, and checks the launch files against the hashes of the builds it expects.
    Launch {
        /// The profile's id, as "bmac profiles list" prints it.
        profile: String,
        /// Print the executable, arguments, environment and working directory instead, one tab-separated
        /// "executable", "arg", "env", "unset" or "cwd" line each, and write nothing.
        #[arg(long, conflicts_with = "check")]
        dry_run: bool,
        /// Start nothing: print "ready" and exit 0 if the game can start now, else print the reason it cannot and
        /// exit 1.
        #[arg(long)]
        check: bool,
        /// For this launch only, have the game create a Unix socket at PATH. Any program run by the same user can
        /// then play the game through that socket: press keys and mouse buttons, turn the camera and type text. PATH
        /// must be absolute, at most 103 bytes long, and not exist yet.
        #[arg(long, value_name = "PATH", conflicts_with = "check")]
        input_socket: Option<PathBuf>,
    },
    /// The files a launch needs beyond the engine and the game version.
    #[command(subcommand)]
    LaunchFiles(LaunchFilesCommand),
    /// Stop the running game, whichever bmac process started it: SIGTERM, then SIGKILL if it has not quit after
    /// 10 s. Prints "stopped" once it has ended, or "no game is running"; both exit 0.
    Stop,
}

#[derive(Subcommand)]
enum LaunchFilesCommand {
    /// Download the launch files into the data folder: first those from fixed release archives (PlayFab 1.9.5, the
    /// graphics set, the compatibility mod), each archive checked by size and sha256, then the libraries a recipe
    /// takes from another game version (1.26.0.2's libmaesdk.so), read out of that version's arm64 split on Google
    /// Play with the signed-in account. Each file is checked by the hash its launch recipe expects. A file already
    /// in place and matching is not fetched again, and an interrupted archive download resumes. Never accepts
    /// Google Play's terms. Prints a progress line per file and whole percent, at most every 500 ms, then "ready".
    /// Signed out, it fetches the archives' files, then prints that a Google sign-in is needed for the rest. On failure
    /// prints the reason, never a URL, cookie or token, and exits 1.
    Fetch,
}

#[derive(Subcommand)]
enum ProfilesCommand {
    /// List the profiles in creation order, one per line. On first use, writes one profile named "Default"
    /// with the newest installed game version.
    List {
        /// Print a JSON array of {"id", "name", "version", "window"} objects instead of lines; version is null for
        /// none, and window is {"width", "height"}, or null for the default size.
        #[arg(long)]
        json: bool,
    },
    /// Add a profile and print it. The name is trimmed and has 1 to 40 characters.
    Create {
        name: String,
        /// The game version's name, for example 1.21.72.01. It need not be installed.
        #[arg(long)]
        version: Option<String>,
    },
    /// Add a profile with another profile's game version and window size, named after it with " copy" at the end, and
    /// print it. A name that would pass 40 characters is cut before the " copy". The new profile starts with copies of
    /// the other one's worlds, packs and game options, but not its Xbox sign-in. Refused while a game runs. If anything
    /// cannot be copied, a symbolic link included, prints the reason and adds no profile.
    Duplicate { id: String },
    /// Rename a profile and print it.
    Rename { id: String, name: String },
    /// Set a profile's game version and print the profile. The version need not be installed.
    SetVersion { id: String, version: String },
    /// Set the size a profile's game window opens at, from 640x360 to 7680x4320 points, and print the profile. A
    /// running game keeps its size.
    SetWindow {
        id: String,
        #[arg(required_unless_present = "default")]
        width: Option<u32>,
        #[arg(required_unless_present = "default")]
        height: Option<u32>,
        /// Clear the size, so the window opens at 1280x720.
        #[arg(long, conflicts_with_all = ["width", "height"])]
        default: bool,
    },
    /// Delete a profile. The last profile is never deleted. The profile's worlds, packs, logs and cache stay on the
    /// disk, but no profile shows them any more.
    Delete {
        id: String,
        /// Delete the profile's worlds, packs, game options, Xbox sign-in, logs and cache too. There is no undo, and
        /// bmac does not ask first. Refused while a game runs.
        #[arg(long)]
        with_data: bool,
    },
}

#[derive(Subcommand)]
enum ContentCommand {
    /// List a profile's worlds, newest played first, one per line: id, name and last played as
    /// "YYYY-MM-DD HH:MM" in UTC (or "-" for never), tab-separated. Last played is when the world was last saved.
    /// A profile that has not run the game yet lists nothing.
    Worlds {
        /// The profile's id, as "bmac profiles list" prints it.
        profile: String,
        /// Print a JSON array of {"id", "name", "last_played", "has_icon"} objects instead of lines; last_played
        /// is in Unix seconds, or null for never.
        #[arg(long)]
        json: bool,
    },
    /// List a profile's resource packs and behaviour packs by name, one per line: kind ("resource_pack" or
    /// "behavior_pack"), id (the pack's folder name), name and version (or "-"), tab-separated. A profile that has
    /// not run the game yet lists nothing.
    Packs {
        /// The profile's id, as "bmac profiles list" prints it.
        profile: String,
        /// Print a JSON array of {"kind", "id", "name", "uuid", "version", "has_icon"} objects instead of lines;
        /// uuid and version are null when the pack's manifest does not give them.
        #[arg(long)]
        json: bool,
    },
    /// Write a world's or pack's icon to a file, as the game data holds it, and print its format, "jpeg" or "png",
    /// which comes from the file's first bytes. Prints "no icon" and writes nothing when there is no icon, when it is
    /// over 2 MiB, a link, or neither a JPEG nor a PNG; both exit 0. An id that is not one "bmac content worlds" or
    /// "bmac content packs" lists for that kind exits 1.
    Icon {
        /// The profile's id, as "bmac profiles list" prints it.
        profile: String,
        kind: ItemArg,
        /// The world's or pack's id, as "bmac content worlds" or "bmac content packs" prints it.
        id: String,
        /// The file to write the icon to. Replaced if it exists.
        #[arg(long)]
        out: PathBuf,
    },
    /// Add a .mcworld, .mcpack or .mcaddon file to a profile, and print one line per added item: kind ("world",
    /// "resource_pack" or "behavior_pack"), id (its folder's name) and name, tab-separated. A world is always added
    /// as a new one. A pack replaces any the profile has of that kind with the same uuid, whatever their version. A
    /// .mcaddon adds every pack and world in it, or none if one of them cannot be added. Refused while the profile's
    /// game runs.
    Import {
        /// The profile's id, as "bmac profiles list" prints it.
        profile: String,
        /// The .mcworld, .mcpack or .mcaddon file. It is left as it is.
        file: PathBuf,
    },
    /// Delete a world or pack from a profile and print "deleted". There is no undo, and bmac does not ask first. An
    /// id that is not one "bmac content worlds" or "bmac content packs" lists for that kind exits 1. Refused while the
    /// profile's game runs.
    Delete {
        /// The profile's id, as "bmac profiles list" prints it.
        profile: String,
        kind: ItemArg,
        /// The world's or pack's id, as "bmac content worlds" or "bmac content packs" prints it.
        // The game's own world ids are random and can start with "-".
        #[arg(allow_hyphen_values = true)]
        id: String,
    },
}

/// The kind of item `bmac content icon` reads and `bmac content delete` deletes.
#[derive(Clone, Copy, ValueEnum)]
enum ItemArg {
    World,
    ResourcePack,
    BehaviorPack,
}

impl From<ItemArg> for ItemKind {
    fn from(kind: ItemArg) -> Self {
        match kind {
            ItemArg::World => Self::World,
            ItemArg::ResourcePack => Self::ResourcePack,
            ItemArg::BehaviorPack => Self::BehaviorPack,
        }
    }
}

#[derive(Subcommand)]
enum GoogleCommand {
    /// Print "signed in" or "not signed in". Never prints a token.
    Status,
    /// Delete every Google item bmac keeps in the Keychain. Exits 0 when there is nothing to delete.
    SignOut,
    /// Trade the oauth_token cookie from Google's sign-in page for an account token kept in the Keychain.
    /// Prints "signed in as <e-mail>", or on failure only the kind of error.
    SignIn {
        /// Read the oauth_token from stdin. It is never taken from arguments or the environment.
        #[arg(long, required = true)]
        oauth_token_stdin: bool,
    },
    /// Check this device in with Google for the signed-in account, finish Google Play's device setup, and keep
    /// what Google assigns in the Keychain. Prints "device checked in", then "terms: accepted or not required", or
    /// "terms: Google asks you to accept the Google Play terms" followed by the terms text. Never accepts the terms
    /// and never prints an id or token.
    Setup,
    /// Print the Google Play terms Google asks this account to accept, or "terms: accepted or not required".
    /// Run "bmac google setup" first. Never accepts without --accept.
    Terms {
        /// Print the terms, then accept them for this account. Prints "terms accepted", or "nothing to accept"
        /// when Google asks for none. Marketing e-mails are always declined.
        #[arg(long)]
        accept: bool,
    },
}

/// Debug builds only, with `BMAC_TOKEN_STORE=memory`: a file of `<key name>=<value>` lines loaded into the empty
/// in-memory store, so binary tests can start signed in and checked in with fake values.
const STORE_SEED_ENV: &str = "BMAC_TOKEN_STORE_SEED";

#[derive(Subcommand)]
enum ApkCommand {
    /// Print package, versionCode, versionName and split from the APK's binary AndroidManifest.xml, one
    /// tab-separated name and value per line. A value the APK does not have prints as "-". A last line, signer, has the
    /// SHA-256 of the certificate the APK is signed with, or says that it has no valid v2 or v3 signature and why.
    Info {
        /// The APK file.
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum VersionsCommand {
    /// List the game versions in upstream's arm64 versiondb, newest first: name, version code, beta or
    /// release, and in-range when bmac can launch it (it has a launch recipe) or out-of-range when not.
    /// Without --all, only releases bmac can launch.
    Remote {
        /// Print a JSON array of {"name", "code", "beta", "runs_on_this_mac"} objects instead of lines;
        /// "runs_on_this_mac" is true when bmac can launch it.
        #[arg(long)]
        json: bool,
        /// List betas and versions bmac cannot launch too.
        #[arg(long)]
        all: bool,
    },
    /// List the game versions installed in bmac's versions folder, newest first, one name per line. Prints
    /// nothing when none is installed.
    Installed {
        /// Print a JSON array of {"name"} objects instead of lines.
        #[arg(long)]
        json: bool,
    },
    /// Ask Google Play whether the signed-in account may download a game version, named as in the version list.
    /// Prints "licensed: yes, 1 base + N splits, <total MB>", or "licensed: no, <why>" and exits non-zero. Never
    /// accepts Google Play's terms, and never prints a download URL, cookie or token.
    Check {
        /// The version name, for example 1.21.72.01.
        name: String,
    },
    /// Download a game version from Google Play, named as in the version list, into bmac's versions folder, and
    /// delete the APKs. For a version bmac can launch, also fetch the launch files that are missing or not the
    /// expected build; an installed version gets only those. Prints the file count and total size once Google's
    /// plan is known, a line per file when only its size can be checked, a progress line per file and whole
    /// percent, at most every 500 ms, then the folder path. Fails at once while another bmac downloads the version.
    /// Never accepts Google Play's terms, and never prints a download URL, cookie or token.
    Download {
        /// The version name, for example 1.21.72.01.
        name: String,
    },
    /// Import a game version into bmac's versions folder and print its name, which comes from its AndroidManifest.xml.
    /// Leaves the folder or files it imports as they are, and refuses a version that is installed.
    ///
    /// From an extracted version's folder, copies AndroidManifest.xml, assets/ and lib/arm64-v8a/, and refuses a
    /// symbolic link among the files it takes. From APK files, installs what they hold, once each of them is found to
    /// carry Minecraft's own signature and Google Play confirms that the signed-in account may download that version;
    /// without both, nothing is written. Never accepts Google Play's terms, and never prints a download URL, cookie or
    /// token.
    Import {
        /// The folder that holds AndroidManifest.xml, or the version's base APK and all its split APKs, in any order.
        #[arg(required = true, value_name = "FOLDER|APK")]
        paths: Vec<PathBuf>,
    },
    /// Delete an installed game version from the disk and print "deleted". There is no undo, and bmac does not ask
    /// first. Profiles that use the version keep it, and their worlds stay. A name that is not one "bmac versions
    /// installed" lists exits 1. Refused while a game runs.
    Delete {
        /// The version name, as "bmac versions installed" prints it.
        name: String,
    },
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return parse_error(error),
    };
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
        Command::Versions(VersionsCommand::Installed { json }) => versions_installed(json),
        Command::Versions(VersionsCommand::Check { name }) => versions_check(&name),
        Command::Versions(VersionsCommand::Download { name }) => versions_download(&name),
        Command::Versions(VersionsCommand::Import { paths }) => versions_import(&paths),
        Command::Versions(VersionsCommand::Delete { name }) => versions_delete(&name),
        Command::Apk(ApkCommand::Info { file }) => apk_info(&file),
        Command::Google(command) => google(command),
        Command::Profiles(command) => profiles(command),
        Command::Content(ContentCommand::Worlds { profile, json }) => {
            content_worlds(&profile, json)
        }
        Command::Content(ContentCommand::Packs { profile, json }) => content_packs(&profile, json),
        Command::Content(ContentCommand::Icon {
            profile,
            kind,
            id,
            out,
        }) => content_icon(&profile, kind.into(), &id, &out),
        Command::Content(ContentCommand::Import { profile, file }) => {
            content_import(&profile, &file)
        }
        Command::Content(ContentCommand::Delete { profile, kind, id }) => {
            content_delete(&profile, kind.into(), &id)
        }
        Command::GameBundle { client } => game_bundle(&client),
        Command::Launch {
            profile,
            dry_run: true,
            input_socket,
            ..
        } => launch_dry_run(&profile, input_socket.as_deref()),
        Command::Launch {
            profile,
            check: true,
            ..
        } => launch_check(&profile),
        Command::Launch {
            profile,
            input_socket,
            ..
        } => launch_profile(&profile, input_socket.as_deref()),
        Command::LaunchFiles(LaunchFilesCommand::Fetch) => launch_files_fetch(),
        Command::Stop => stop(),
    }
}

fn launch_files_fetch() -> ExitCode {
    let mut progress = ProgressLines::default();
    let mut on_event = |event: launch_files::Event<'_>| {
        let launch_files::Event::Progress {
            archive,
            done,
            size,
        } = event;
        if let Some(line) = progress.next(archive, done, size) {
            let _ = writeln!(io::stdout(), "{line}");
        }
    };
    let mut fetched = || -> CliResult<()> {
        let data_dir = paths::data_dir()?;
        let sources = Sources::for_this_build()?;
        let substitutes = launch::substitute_files()?;
        let (http, cancel) = (Http::new(), AtomicBool::new(false));
        launch_files::fetch(&http, &data_dir, &sources, &mut on_event, &cancel)?;
        let store = open_store()?;
        Ok(launch_files::fetch_substitutes(
            &http,
            &Google::from_env(),
            &*store,
            &data_dir,
            &substitutes,
            &mut on_event,
            &cancel,
        )?)
    };
    match fetched() {
        Ok(()) => write_stdout("ready\n"),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn stop() -> ExitCode {
    let stopped = || -> CliResult<_> { Ok(launch::stop_running(&paths::data_dir()?)?) };
    match stopped() {
        Ok(Some(_)) => write_stdout("stopped\n"),
        Ok(None) => write_stdout("no game is running\n"),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn launch_dry_run(profile: &str, input_socket: Option<&Path>) -> ExitCode {
    let planned = || -> CliResult<Launch> {
        let socket = input_socket.map(InputSocket::new).transpose()?;
        let planned = launch::plan(&paths::data_dir()?, &launch::engine_dir()?, profile)?;
        Ok(match &socket {
            Some(socket) => planned.with_input_socket(socket),
            None => planned,
        })
    };
    match planned() {
        Ok(planned) => write_stdout(&dry_run_text(&planned)),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// [`launch::check`] for `profile` on this Mac's data folder and pinned engine.
fn checked(profile: &str) -> CliResult<Launch> {
    Ok(launch::check(
        &paths::data_dir()?,
        &launch::engine_dir()?,
        profile,
    )?)
}

/// The answer is the output, so a reason goes to stdout like "ready" does.
fn launch_check(profile: &str) -> ExitCode {
    match checked(profile) {
        Ok(_) => write_stdout("ready\n"),
        Err(reason) => {
            let _ = write_stdout(&format!("{reason}\n"));
            ExitCode::FAILURE
        }
    }
}

fn launch_profile(profile: &str, input_socket: Option<&Path>) -> ExitCode {
    let inputs = || -> CliResult<_> {
        let socket = input_socket.map(InputSocket::new).transpose()?;
        Ok((paths::data_dir()?, launch::engine_dir()?, socket))
    };
    let (data_dir, engine_dir, socket) = match inputs() {
        Ok(inputs) => inputs,
        Err(error) => {
            eprintln!("bmac: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut steps = LaunchSteps {
        stop: Arc::new(AtomicBool::new(false)),
        echo: Echo::default(),
    };
    let begun = match &socket {
        Some(socket) => {
            launch::begin_with_input_socket(&data_dir, &engine_dir, profile, socket, &mut steps)
        }
        None => launch::begin(&data_dir, &engine_dir, profile, &mut steps),
    };
    let started = match begun {
        Ok(started) => started,
        Err(LaunchEnd::Stopped) => return ExitCode::SUCCESS,
        Err(LaunchEnd::Failed(error)) => {
            eprintln!("bmac: {error}");
            return ExitCode::FAILURE;
        }
    };
    let LaunchSteps { stop, mut echo } = steps;
    let (game, reader) = (started.playing, started.log);
    eprintln!("bmac: game started, pid {}", game.pid());
    announce_stop(Arc::clone(&stop));
    match game.wait_following(&stop, reader, |line| echo.line(line)) {
        Ok(Outcome::Quit | Outcome::Stopped) => ExitCode::SUCCESS,
        Ok(outcome) => {
            eprintln!("bmac: {outcome}");
            let code = match outcome {
                Outcome::Incompatible => launch::INCOMPATIBLE_EXIT,
                Outcome::Crashed(Crash::Code(code)) => code,
                _ => 1,
            };
            ExitCode::from(u8::try_from(code).ok().filter(|&c| c != 0).unwrap_or(1))
        }
        Err(error) => {
            eprintln!("bmac: could not wait for the game: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `bmac launch`'s own part of [`launch::begin`]: Ctrl+C is watched from a passed check on, a Ctrl+C during the
/// preparation ends the launch before the game starts, and the log's path is the first line of output.
struct LaunchSteps {
    stop: Arc<AtomicBool>,
    echo: Echo,
}

/// Why [`launch::begin`] started no game for `bmac launch`.
enum LaunchEnd {
    /// A Ctrl+C before the game started, which ends `bmac launch` without an error.
    Stopped,
    Failed(String),
}

impl From<launch::LaunchError> for LaunchEnd {
    fn from(error: launch::LaunchError) -> Self {
        Self::Failed(error.to_string())
    }
}

impl launch::Steps for LaunchSteps {
    type Error = LaunchEnd;

    fn checked(&mut self) -> Result<(), LaunchEnd> {
        for signal in [SIGINT, SIGTERM] {
            signal_hook::flag::register(signal, Arc::clone(&self.stop)).map_err(|error| {
                LaunchEnd::Failed(format!("could not watch for Ctrl+C: {error}"))
            })?;
        }
        Ok(())
    }

    fn waiting(&mut self) {
        eprintln!("bmac: waiting for another bmac");
    }

    fn prepared(&mut self) -> Result<(), LaunchEnd> {
        if self.stop.load(Ordering::SeqCst) {
            return Err(LaunchEnd::Stopped);
        }
        Ok(())
    }

    fn log_opened(&mut self, log: &GameLog) {
        self.echo.line(&format!("log: {}", log.path().display()));
    }
}

/// Copies the game's lines to stdout. Once stdout is closed, as when a reader such as `head` stops early, the rest
/// is dropped; the game and the log go on.
#[derive(Default)]
struct Echo {
    closed: bool,
}

impl Echo {
    fn line(&mut self, line: &str) {
        if self.closed {
            return;
        }
        let mut stdout = io::stdout().lock();
        self.closed = writeln!(stdout, "{line}")
            .and_then(|()| stdout.flush())
            .is_err();
    }
}

/// Says once that the game is being stopped, as a stop can take up to [`launch::STOP_GRACE`].
fn announce_stop(stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        while !stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(50));
        }
        eprintln!("bmac: stopping the game");
    });
}

fn dry_run_text(planned: &Launch) -> String {
    let mut text = format!("executable\t{}\n", planned.executable().display());
    for arg in planned.args() {
        text.push_str(&format!("arg\t{}\n", arg.to_string_lossy()));
    }
    for (name, value) in planned.env() {
        text.push_str(&format!("env\t{name}={}\n", value.display()));
    }
    for name in planned.env_removed() {
        text.push_str(&format!("unset\t{name}\n"));
    }
    text.push_str(&format!("cwd\t{}\n", planned.working_dir().display()));
    text
}

fn game_bundle(client: &Path) -> ExitCode {
    let built = || -> CliResult<_> {
        Ok(gamebundle::ensure(
            &paths::data_dir()?,
            client,
            gamebundle::ICON,
        )?)
    };
    match built() {
        Ok(bundle) => write_stdout(&format!("{}\n", bundle.executable().display())),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// clap quotes the argument it rejects, and on `google sign-in` that argument may be a token, so there the
/// message is a fixed text. Help and version output, and every other command, are clap's own.
fn parse_error(error: clap::Error) -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let sign_in = args.iter().any(|arg| arg == "google") && args.iter().any(|arg| arg == "sign-in");
    if !sign_in || !error.use_stderr() {
        error.exit();
    }
    eprintln!("bmac: the token is read from stdin only: bmac google sign-in --oauth-token-stdin");
    ExitCode::from(2)
}

fn google(command: GoogleCommand) -> ExitCode {
    let line = match command {
        GoogleCommand::SignIn { .. } => {
            google_sign_in().map(|email| format!("signed in as {email}"))
        }
        GoogleCommand::Setup => google_setup(),
        GoogleCommand::Terms { accept } => google_terms(accept),
        GoogleCommand::Status => google_store(|store| {
            keychain::signed_in(store).map(|yes| if yes { "signed in" } else { "not signed in" })
        }),
        GoogleCommand::SignOut => google_store(|store| {
            keychain::sign_out(store).map(|deleted| {
                if deleted == 0 {
                    "nothing to delete"
                } else {
                    "signed out"
                }
            })
        }),
    };
    match line {
        Ok(line) => write_stdout(&format!("{line}\n")),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

type CliResult<T> = Result<T, Box<dyn std::error::Error>>;

fn google_store(
    run: impl FnOnce(&dyn TokenStore) -> Result<&'static str, keychain::Error>,
) -> CliResult<String> {
    let store = open_store()?;
    Ok(run(&*store)?.to_owned())
}

/// The Keychain, or in debug builds the store `BMAC_TOKEN_STORE` names, seeded from `BMAC_TOKEN_STORE_SEED`.
fn open_store() -> CliResult<Box<dyn TokenStore>> {
    let backend = Backend::from_env()?;
    let store = backend.open();
    let seed = std::env::var_os(STORE_SEED_ENV).filter(|_| backend == Backend::Memory);
    if let Some(path) = seed {
        let text = std::fs::read_to_string(path).map_err(|_| "could not read the store seed")?;
        for line in text.lines() {
            let (name, value) = line.split_once('=').ok_or("bad line in the store seed")?;
            let key = Key::ALL
                .into_iter()
                .find(|key| key.name() == name)
                .ok_or("unknown key in the store seed")?;
            store.set(key, &Secret::new(value))?;
        }
    }
    Ok(store)
}

/// The error is a fixed category: it never holds the token, Google's answer or the URL.
fn google_sign_in() -> CliResult<String> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|_| "could not read stdin")?;
    let oauth_token = Secret::new(input.trim());
    drop(input);
    if oauth_token.expose().is_empty() {
        return Err("no token on stdin".into());
    }
    let store = open_store()?;
    let http = Http::new();
    let client = Client::new(&http, &Google::from_env());
    Ok(google_client::sign_in(&client, &*store, &oauth_token)?)
}

/// The error names the step and never holds an id, token or URL.
fn google_setup() -> CliResult<String> {
    let store = open_store()?;
    let http = Http::new();
    let google = Google::from_env();
    checkin::check_in(&http, &google, &*store)?;
    let terms = play::setup(&http, &google, &*store)?;
    Ok(format!("device checked in\n{terms}"))
}

/// Passing `--accept` is the user's explicit action (ADR-002): the only place the CLI makes a [`TermsConsent`],
/// and only for the terms it just printed.
fn google_terms(accept: bool) -> CliResult<String> {
    let store = open_store()?;
    let http = Http::new();
    let google = Google::from_env();
    let state = play::setup(&http, &google, &*store)?;
    let shown = match (&state, accept) {
        (TermsState::NotRequired, true) => return Ok("nothing to accept".into()),
        (TermsState::Required { .. }, false) => {
            return Ok(format!(
                "{state}\nRun \"bmac google terms --accept\" to accept"
            ));
        }
        (TermsState::NotRequired, false) => return Ok(state.to_string()),
        (TermsState::Required { content, .. }, true) => content,
    };
    // The user sees what they accept before it is sent; if the terms cannot be printed, nothing is sent.
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{state}")
        .and_then(|()| stdout.flush())
        .map_err(|_| "could not print the terms; nothing was accepted")?;
    drop(stdout);
    let accepted = play::accept_shown_terms(
        &http,
        &google,
        &*store,
        shown,
        TermsConsent::from_user_action,
    )?;
    Ok(match accepted {
        Acceptance::Accepted => "terms accepted",
        Acceptance::NothingToAccept => "nothing to accept",
    }
    .into())
}

fn apk_info(file: &Path) -> ExitCode {
    match apk::read_info(file) {
        Ok(info) => {
            let signer = match signature::signer(file) {
                Ok(certificate) => certificate.to_string(),
                Err(error @ SignatureError::Read(_)) => {
                    eprintln!("bmac: {error}");
                    return ExitCode::FAILURE;
                }
                Err(error) => format!("no valid signature: {error}"),
            };
            write_stdout(&format!("{info}\nsigner\t{signer}\n"))
        }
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
        eprintln!("bmac: no release in the list is one bmac can launch; --all lists every version");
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

fn versions_installed(json: bool) -> ExitCode {
    let listed = || -> CliResult<_> { Ok(installed::list(&paths::data_dir()?)?) };
    let versions = match listed() {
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
        versions
            .iter()
            .map(|version| format!("{}\n", version.name()))
            .collect()
    };
    write_stdout(&text)
}

fn versions_import(picked: &[PathBuf]) -> ExitCode {
    let imported = || -> CliResult<String> {
        let data_dir = paths::data_dir()?;
        if let [path] = picked {
            let meta = std::fs::metadata(path)
                .map_err(|error| format!("could not open the folder or APK: {error}"))?;
            if !meta.is_file() {
                return Ok(version_import::import_folder(&data_dir, path)?);
            }
        }
        Ok(version_import::import_apks(
            &Http::new(),
            &Google::from_env(),
            &*open_store()?,
            &data_dir,
            picked,
        )?)
    };
    match imported() {
        Ok(name) => write_stdout(&format!("{name}\n")),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn versions_delete(name: &str) -> ExitCode {
    let deleted = || -> CliResult<()> { Ok(installed::delete(&paths::data_dir()?, name)?) };
    match deleted() {
        Ok(()) => write_stdout("deleted\n"),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn profiles(command: ProfilesCommand) -> ExitCode {
    let text = || -> CliResult<String> {
        let data_dir = paths::data_dir()?;
        Ok(match command {
            ProfilesCommand::List { json: true } => {
                serde_json::to_string(&profiles::list(&data_dir)?)? + "\n"
            }
            ProfilesCommand::List { json: false } => profiles::list(&data_dir)?
                .iter()
                .map(profile_line)
                .collect(),
            ProfilesCommand::Create { name, version } => {
                profile_line(&profiles::create(&data_dir, &name, version.as_deref())?)
            }
            ProfilesCommand::Duplicate { id } => {
                profile_line(&profiles::duplicate(&data_dir, &id)?)
            }
            ProfilesCommand::Rename { id, name } => {
                profile_line(&profiles::rename(&data_dir, &id, &name)?)
            }
            ProfilesCommand::SetVersion { id, version } => {
                profile_line(&profiles::set_version(&data_dir, &id, &version)?)
            }
            ProfilesCommand::SetWindow {
                id, width, height, ..
            } => {
                let size = width
                    .zip(height)
                    .map(|(width, height)| WindowSize::new(width, height))
                    .transpose()?;
                profile_line(&profiles::set_window(&data_dir, &id, size)?)
            }
            ProfilesCommand::Delete { id, with_data } => {
                if with_data {
                    profiles::delete_with_data(&data_dir, &id)?;
                } else {
                    profiles::delete(&data_dir, &id)?;
                }
                format!("deleted {id}\n")
            }
        })
    };
    match text() {
        Ok(text) => write_stdout(&text),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Names hold no tab or line break, as control characters are refused, so the columns stay apart.
fn profile_line(profile: &Profile) -> String {
    format!(
        "{}\t{}\t{}\n",
        profile.id(),
        profile.name(),
        profile.version().unwrap_or("-")
    )
}

fn content_worlds(profile: &str, json: bool) -> ExitCode {
    let text = || -> CliResult<String> {
        let worlds = content::worlds(&paths::data_dir()?, profile)?;
        Ok(if json {
            serde_json::to_string(&worlds)? + "\n"
        } else {
            worlds.iter().map(world_line).collect()
        })
    };
    match text() {
        Ok(text) => write_stdout(&text),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Names hold no tab or line break, as control characters are removed, so the columns stay apart.
fn world_line(world: &World) -> String {
    format!(
        "{}\t{}\t{}\n",
        world.id(),
        world.name(),
        world
            .last_played()
            .map_or_else(|| "-".to_owned(), content::utc_minute)
    )
}

fn content_packs(profile: &str, json: bool) -> ExitCode {
    let text = || -> CliResult<String> {
        let packs = content::packs(&paths::data_dir()?, profile)?;
        Ok(if json {
            serde_json::to_string(&packs)? + "\n"
        } else {
            packs.iter().map(pack_line).collect()
        })
    };
    match text() {
        Ok(text) => write_stdout(&text),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Names and versions hold no tab or line break, as control characters are removed, so the columns stay apart.
fn pack_line(pack: &Pack) -> String {
    format!(
        "{}\t{}\t{}\t{}\n",
        pack.kind().as_str(),
        pack.id(),
        pack.name(),
        pack.version().unwrap_or("-")
    )
}

fn content_icon(profile: &str, kind: ItemKind, id: &str, out: &Path) -> ExitCode {
    let text = || -> CliResult<String> {
        let Some(icon) = content::icon(&paths::data_dir()?, profile, kind, id)? else {
            return Ok("no icon\n".to_owned());
        };
        std::fs::write(out, icon.bytes())
            .map_err(|error| format!("could not write the icon: {error}"))?;
        Ok(format!("{}\n", icon.format().as_str()))
    };
    match text() {
        Ok(text) => write_stdout(&text),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn content_import(profile: &str, file: &Path) -> ExitCode {
    let text = || -> CliResult<String> {
        let imported = content::import(&paths::data_dir()?, profile, file)?;
        Ok(imported.added().iter().map(added_line).collect())
    };
    match text() {
        Ok(text) => write_stdout(&text),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn content_delete(profile: &str, kind: ItemKind, id: &str) -> ExitCode {
    let deleted =
        || -> CliResult<()> { Ok(content::delete(&paths::data_dir()?, profile, kind, id)?) };
    match deleted() {
        Ok(()) => write_stdout("deleted\n"),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Names hold no tab or line break, as control characters are removed, so the columns stay apart.
fn added_line(added: &Added) -> String {
    format!(
        "{}\t{}\t{}\n",
        added.kind().as_str(),
        added.id(),
        added.name()
    )
}

/// The version code of `name` in the version list, which is read before anything is sent to Google.
fn version_code(name: &str) -> CliResult<u64> {
    match versiondb::code_of(&Http::new(), &Endpoints::from_env(), name) {
        Err(VersionDbError::NotListed) => Err(format!(
            "{name:?} is not in the version list; \"bmac versions remote --all\" lists them"
        )
        .into()),
        found => Ok(found?),
    }
}

fn versions_check(name: &str) -> ExitCode {
    let (code, store) = match version_code(name).and_then(|code| Ok((code, open_store()?))) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("bmac: {error}");
            return ExitCode::FAILURE;
        }
    };
    match delivery::plan(&Http::new(), &Google::from_env(), &*store, code) {
        Ok(plan) => write_stdout(&format!("{plan}\n")),
        Err(error @ DeliveryError::NotOffered { .. }) => {
            let _ = write_stdout(&format!("licensed: no, {error}\n"));
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

fn versions_download(name: &str) -> ExitCode {
    let mut progress = ProgressLines::default();
    let mut on_event = |event: Event<'_>| {
        let line = match event {
            Event::Planned { files, total } => planned_line(files, total),
            Event::File {
                name,
                no_digest: Some(why),
                ..
            } => format!("{name}: size check only ({why})"),
            Event::File { .. } => return,
            Event::Progress { name, done, size } => match progress.next(name, done, size) {
                Some(line) => line,
                None => return,
            },
            Event::Extracting => "extracting".to_owned(),
            Event::NotDeleted { files, folder } => {
                eprintln!(
                    "bmac: warning: could not delete {files} downloaded APK file(s) in {}",
                    folder.display()
                );
                return;
            }
        };
        let _ = writeln!(io::stdout(), "{line}");
    };
    let result = version_code(name).and_then(|code| {
        let store = open_store()?;
        let data_dir = paths::data_dir()?;
        let launch_files = LaunchFiles::for_version(name)?;
        let path = install::make_ready(
            &Http::new(),
            &Google::from_env(),
            &*store,
            &data_dir,
            name,
            code,
            &launch_files,
            &mut on_event,
            &AtomicBool::new(false),
        )?;
        Ok(path)
    });
    match result {
        Ok(path) => write_stdout(&format!("{}\n", path.display())),
        Err(error) => {
            eprintln!("bmac: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The progress lines of a download, one per file and whole percent.
#[derive(Default)]
struct ProgressLines {
    /// The file and percent of the last line.
    last: Option<(String, u64)>,
}

impl ProgressLines {
    /// `base.apk: 42% of 22.8 MB`: how far one file's download is, or `None` when the last line said the same.
    fn next(&mut self, name: &str, done: u64, size: u64) -> Option<String> {
        let percent = done.saturating_mul(100) / size.max(1);
        if matches!(&self.last, Some((file, shown)) if file == name && *shown == percent) {
            return None;
        }
        self.last = Some((name.to_owned(), percent));
        Some(format!(
            "{name}: {percent}% of {:.1} MB",
            size as f64 / 1_000_000.0
        ))
    }
}

/// `12 files, 770.1 MB`: what a download fetches, launch files included.
fn planned_line(files: usize, total: u64) -> String {
    let noun = if files == 1 { "file" } else { "files" };
    format!("{files} {noun}, {:.1} MB", total as f64 / 1_000_000.0)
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

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{Cli, Command, LaunchFilesCommand, ProgressLines, planned_line};

    #[test]
    fn game_bundle_takes_the_client_path() {
        let cli = Cli::try_parse_from(["bmac", "game-bundle", "--client", "bin/client"]).unwrap();
        assert!(
            matches!(cli.command, Command::GameBundle { client } if client.as_os_str() == "bin/client")
        );
        assert!(Cli::try_parse_from(["bmac", "game-bundle"]).is_err());
    }

    #[test]
    fn launch_takes_a_profile_and_either_dry_run_or_check() {
        let cli = Cli::try_parse_from(["bmac", "launch", "p2", "--dry-run"]).unwrap();
        assert!(
            matches!(cli.command, Command::Launch { profile, dry_run: true, check: false, input_socket: None } if profile == "p2")
        );
        let cli = Cli::try_parse_from(["bmac", "launch", "p2", "--check"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Launch {
                dry_run: false,
                check: true,
                ..
            }
        ));
        let cli = Cli::try_parse_from(["bmac", "launch", "p2"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Launch {
                dry_run: false,
                check: false,
                input_socket: None,
                ..
            }
        ));
        let cli =
            Cli::try_parse_from(["bmac", "launch", "p2", "--input-socket", "/tmp/in"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Launch { input_socket: Some(path), .. } if path.as_os_str() == "/tmp/in"
        ));
        assert!(Cli::try_parse_from(["bmac", "launch", "p2", "--input-socket"]).is_err());
        assert!(
            Cli::try_parse_from([
                "bmac",
                "launch",
                "p2",
                "--check",
                "--input-socket",
                "/tmp/in"
            ])
            .is_err()
        );
        assert!(Cli::try_parse_from(["bmac", "launch"]).is_err());
        assert!(Cli::try_parse_from(["bmac", "launch", "p2", "--check", "--dry-run"]).is_err());
    }

    #[test]
    fn stop_takes_no_arguments() {
        let cli = Cli::try_parse_from(["bmac", "stop"]).unwrap();
        assert!(matches!(cli.command, Command::Stop));
        assert!(Cli::try_parse_from(["bmac", "stop", "p2"]).is_err());
    }

    #[test]
    fn launch_files_fetch_takes_no_arguments() {
        let cli = Cli::try_parse_from(["bmac", "launch-files", "fetch"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::LaunchFiles(LaunchFilesCommand::Fetch)
        ));
        assert!(Cli::try_parse_from(["bmac", "launch-files"]).is_err());
        assert!(Cli::try_parse_from(["bmac", "launch-files", "fetch", "x"]).is_err());
    }

    #[test]
    fn a_progress_line_gives_percent_and_megabytes_once_per_file_and_whole_percent() {
        let mut lines = ProgressLines::default();
        let shown: Vec<String> = [
            ("a.zip", 10_276_272, 20_552_544),
            ("a.zip", 10_276_273, 20_552_544),
            ("a.zip", 10_481_797, 20_552_544),
            ("a.zip", 10_481_798, 20_552_544),
            ("b.zip", 5_100, 10_000),
            ("b.zip", 10_000, 10_000),
            ("empty", 0, 0),
        ]
        .into_iter()
        .filter_map(|(name, done, size)| lines.next(name, done, size))
        .collect();
        assert_eq!(
            shown,
            [
                "a.zip: 50% of 20.6 MB",
                "a.zip: 51% of 20.6 MB",
                "b.zip: 51% of 0.0 MB",
                "b.zip: 100% of 0.0 MB",
                "empty: 0% of 0.0 MB",
            ]
        );
    }

    #[test]
    fn the_planned_line_counts_files_and_megabytes() {
        assert_eq!(planned_line(12, 770_100_000), "12 files, 770.1 MB");
        assert_eq!(planned_line(1, 49_999), "1 file, 0.0 MB");
    }
}
