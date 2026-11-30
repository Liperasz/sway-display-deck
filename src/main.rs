mod app;
mod ipc;
mod layout;
mod lid;
mod model;
mod persist;
mod sway;
mod theme;
mod ui;

use std::env;
use std::process::ExitCode;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const USAGE: &str = "\
Usage: sway-display-deck [COMMAND]

Without a command, opens the display settings.

Commands:
  lid close   turn the built-in screen off if another screen is on (used by sway)
  lid open    turn the built-in screen back on (used by sway)
  -h, --help  show this help
  -V, --version";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    let result = match args.as_slice() {
        [] => run_tui(),
        ["lid", "close"] => lid::close(),
        ["lid", "open"] => lid::open(),
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("sway-display-deck {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(format!("unknown arguments\n\n{USAGE}").into()),
    };

    if let Err(e) = result {
        eprintln!("sway-display-deck: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

// connects before touching the terminal, so a missing sway is a plain error message
fn run_tui() -> Result<()> {
    let mut app = app::App::new()?;

    // ratatui::init also restores the terminal if the app panics
    let mut terminal = ratatui::init();
    let result = app.run(&mut terminal);
    ratatui::restore();

    result
}
