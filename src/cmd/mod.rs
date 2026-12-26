mod upg;
mod list;
mod path;
mod read;

use {
    crate::symbol::MissingSymbol,
    anyhow::Result,
    clap::{Parser, error::ErrorKind},
    std::io::{self, Write},
};

fn batch(symbols: Vec<String>, mut render: impl FnMut(&str) -> Result<String>) -> Result<bool> {
    let mut stdout = io::stdout().lock();
    let mut success = true;
    let mut printed = false;
    let mut hint = None;

    for symbol in symbols {
        match render(&symbol) {
            Ok(text) if text.is_empty() => continue,
            Ok(text) => {
                if printed {
                    writeln!(stdout)?;
                }
                writeln!(stdout, "{text}")?;
                printed = true;
            }
            Err(error) => {
                eprintln!("symx: {error:#}");
                if let Ok(missing) = error.downcast::<MissingSymbol>() {
                    hint = missing.hint;
                }
                success = false;
            }
        }
    }

    if let Some(hint) = hint {
        eprintln!("{hint}");
    }
    Ok(success)
}

#[derive(Parser)]
#[command(version, about)]
enum Cli {
    /// Upgrade symx to the latest GitHub release.
    Upgrade,

    /// List package exports or members of a symbol.
    List(list::Args),

    /// Show declarations for one or more symbols.
    Read(read::Args),

    /// Print the package directory or symbol locations.
    Path(path::Args),
}

/// Returns false if any requested symbol failed.
pub fn dispatch() -> Result<bool> {
    let success = match Cli::try_parse() {
        Ok(Cli::Upgrade) => return upg::run(),
        Ok(Cli::List(args)) => list::run(args)?,
        Ok(Cli::Path(args)) => path::run(args)?,
        Ok(Cli::Read(args)) => read::run(args)?,

        // Run the upgrade check on `--version` calls as well.
        Err(error) if error.kind() == ErrorKind::DisplayVersion => {
            error.print()?;
            true
        }

        Err(error) => error.exit(),
    };

    if success {
        let _ = upg::check();
    }

    Ok(success)
}
