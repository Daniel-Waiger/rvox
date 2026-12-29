// NOTE: deliberately a console-subsystem binary (no `windows_subsystem = "windows"`)
// so the headless commands can print. A GUI-only build can add it later.

use clap::Parser;
use rvox_app::cli::Cli;
use rvox_session::Settings;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = Cli::parse();
    // Logging and the panic hook come first so everything after is recorded.
    start_log(&cli);
    let result = match cli.command.clone() {
        Some(cmd) => rvox_app::headless::run(cmd, cli.backend),
        None => rvox_app::app::run(cli),
    };
    match result {
        Ok(()) => {
            rvox_session::end_log(Ok(()));
            ExitCode::SUCCESS
        }
        Err(e) => {
            rvox_session::end_log(Err(&format!("{e:#}")));
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Start the run log of this run and write what runs, on what.
fn start_log(cli: &Cli) {
    if cli.tour_check {
        return; // only reads the script
    }
    // A tour never writes into the log folder of the user, nor deletes logs there.
    let tour_dir = cli.tour.is_some().then(|| {
        std::env::var_os(rvox_session::runlog::ENV_DIR)
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| cli.tour_out.clone().unwrap_or_else(|| PathBuf::from("tour-out")).join(".tour-logs"))
    });
    let log_file = rvox_session::init_logging(tour_dir.as_deref(), log::LevelFilter::Info);
    rvox_session::install_panic_hook();
    match &log_file {
        Ok(p) => {
            let mode = match (&cli.command, &cli.tour) {
                (Some(_), _) => "mode: command".to_string(),
                (None, Some(t)) => format!("{} (tour {})", rvox_session::runlog::WINDOW_MARK, t.display()),
                (None, None) => rvox_session::runlog::WINDOW_MARK.to_string(),
            };
            let settings = match &cli.tour {
                Some(_) => Some(cli.tour_out.clone().unwrap_or_else(|| PathBuf::from("tour-out")).join(".tour-settings")),
                None => Settings::default_dir(),
            };
            // Paths and words with spaces in quotes, as given otherwise.
            let args: Vec<String> = std::env::args_os()
                .map(|a| a.to_string_lossy().into_owned())
                .map(|a| if a.contains([' ', '\\', '/']) { format!("\"{a}\"") } else { a })
                .collect();
            let build = format!("{}{}", env!("RVOX_BUILD"), if cfg!(debug_assertions) { " (debug)" } else { "" });
            rvox_session::log_header(env!("CARGO_PKG_VERSION"), &build, &mode, &args, settings.as_deref());
            log::info!("log file {}", p.display());
        }
        Err(e) => eprintln!("warning: logging to a file is not available: {e}"),
    }
}
