mod upg;
mod list;
mod path;
mod read;

use {
    anyhow::Result,
    clap::Parser,
    std::io::{self, Write},
};

fn batch(symbols: Vec<String>, mut render: impl FnMut(&str) -> Result<String>) -> Result<bool> {
    let mut stdout = io::stdout().lock();
    let mut success = true;
    let mut printed = false;

    for symbol in symbols {
        match render(&symbol) {
            Ok(text) => {
                if printed {
                    writeln!(stdout)?;
                }
                writeln!(stdout, "{text}")?;
                printed = true;
            }
            Err(error) => {
                eprintln!("symx: {error:#}");
                success = false;
            }
        }
    }

    Ok(success)
}

#[derive(Parser)]
#[command(version, about)]
enum Cli {
    /// Upgrade symx to the latest GitHub release.
    Upgrade,

    /// List the public exports of a package.
    List(list::Args),

    /// Show declarations for one or more symbols.
    Read(read::Args),

    /// Print the package directory or the locations of the specified symbols.
    Path(path::Args),
}

/// Returns false if any requested symbol failed.
pub fn dispatch() -> Result<bool> {
    let success = match Cli::parse() {
        Cli::Upgrade => return upg::run(),
        Cli::List(args) => list::run(args),
        Cli::Path(args) => path::run(args),
        Cli::Read(args) => read::run(args),
    }?;

    if success {
        let _ = upg::check();
    }

    Ok(success)
}
