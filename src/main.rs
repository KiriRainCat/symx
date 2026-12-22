mod cmd;
mod symbol;
mod output;

use std::{io, process::ExitCode};

fn main() -> ExitCode {
    match cmd::dispatch() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("symx: {error:#}");
            ExitCode::FAILURE
        }
    }
}
