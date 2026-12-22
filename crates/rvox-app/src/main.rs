// NOTE: deliberately a console-subsystem binary (no `windows_subsystem = "windows"`)
// so the headless commands can print. A GUI-only build can add it later.

use clap::Parser;
use rvox_app::cli::Cli;
use std::process::ExitCode;

fn main() -> ExitCode {
    // Logging and the panic hook come first so everything after is recorded.
    let log_file = rvox_session::init_logging(None, log::LevelFilter::Info);
    rvox_session::install_panic_hook();
    match &log_file {
        Ok(p) => log::info!("RVox {} starting, log file {}", env!("CARGO_PKG_VERSION"), p.display()),
        Err(e) => eprintln!("warning: logging to a file is not available: {e}"),
    }
    let cli = Cli::parse();
    let result = match cli.command.clone() {
        Some(cmd) => rvox_app::headless::run(cmd, cli.backend),
        None => rvox_app::app::run(cli),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e:#}");
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
