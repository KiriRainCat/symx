mod upg;
mod list;
mod path;
mod read;

use {
    crate::symbol::{Missing, Package, Resolved, Session, resolve},
    anyhow::Result,
    clap::{Parser, error::ErrorKind},
    std::io::{self, Write},
};

fn shell_arg(arg: &str) -> String {
    if arg.chars().all(|c| c.is_ascii_alphanumeric() || "_./@-".contains(c)) {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

fn batch(package: Package, symbols: Vec<String>, mut render: impl FnMut(&mut Session, &Resolved) -> Result<String>) -> Result<bool> {
    let mut session = Session::open(package, &symbols)?;
    let mut stdout = io::stdout().lock();
    let mut success = true;
    let mut printed = false;
    let mut hint = None;
    let single = symbols.len() == 1;

    for symbol in symbols {
        match resolve(&mut session, &symbol).and_then(|resolved| render(&mut session, &resolved)) {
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
                if let Ok(missing) = error.downcast::<Missing>()
                    && missing.suggestion.is_none()
                    && (single || missing.parent.is_none())
                {
                    hint = Some(missing);
                }
                success = false;
            }
        }
    }

    if !printed && let Some(missing) = hint {
        if let Some(parent) = missing.parent {
            eprintln!("hint: list members with `symx list {} {}`", shell_arg(&session.name), shell_arg(&parent));
        } else if let Some(entries) = session.entry_hint() {
            eprintln!("{entries}");
        }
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
