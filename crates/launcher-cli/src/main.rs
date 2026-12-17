use clap::{Parser, Subcommand};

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
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Command::Version => println!("{}", launcher_core::app_version()),
    }
}
