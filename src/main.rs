mod app;
mod event;
mod history;
mod system;
mod ui;

use std::io::{self, IsTerminal};
use std::process::ExitCode;

use app::App;

fn main() -> ExitCode {
    if !io::stdout().is_terminal() {
        eprintln!("rtop: stdout is not a terminal");
        return ExitCode::FAILURE;
    }

    // `ratatui::run` restores the terminal on return and on panic.
    match ratatui::run(|terminal| App::new().run(terminal)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rtop: {err}");
            ExitCode::FAILURE
        }
    }
}
