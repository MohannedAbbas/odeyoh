#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(
    name = "odeyoh-settings",
    version,
    about = "Reference settings and indicator app for odeyoh"
)]
struct Args {
    /// Control socket path (default: $XDG_RUNTIME_DIR/odeyoh/odeyohd.sock)
    #[arg(long)]
    socket: Option<PathBuf>,

    /// Daemon environment file (default: $XDG_CONFIG_HOME/odeyoh/odeyohd.env)
    #[arg(long)]
    config: Option<PathBuf>,
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    #[cfg(feature = "gui")]
    {
        odeyoh_settings::ui::run(args.socket, args.config)
    }
    #[cfg(not(feature = "gui"))]
    {
        let _ = args;
        Err("odeyoh-settings was built without the `gui` feature".to_owned())
    }
}
