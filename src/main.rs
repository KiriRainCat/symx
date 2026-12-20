mod cli;
mod package;
mod compiler;
mod resolve;
mod list;
mod read;
mod print;
mod reference;
mod docs;

use std::{io, process::ExitCode};

fn main() -> ExitCode {
    match cli::run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("symx: {error:#}");
            ExitCode::FAILURE
        }
    }
}
