mod upg;
mod list;
mod path;
mod read;

use {
    crate::symbol::{Missing, Package, Reason, Resolved, Session, resolve},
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
    let mut session = Session::open(package)?;
    let mut stdout = io::stdout().lock();
    let mut success = true;
    let mut printed = false;
    let mut missing_root = false;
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
                success = false;
                let Ok(missing) = error.downcast::<Missing>() else { continue };
                match (missing.reason, missing.parent) {
                    (Reason::NotFound(None), None) => missing_root = true,
                    (Reason::NotFound(None), Some(parent)) if single => {
                        eprintln!("hint: list members with `symx list {} {}`", shell_arg(&session.name), shell_arg(&parent));
                    }
                    (Reason::Partial, Some(parent)) if single => {
                        eprintln!("hint: inspect the union with `symx read {} {}`", shell_arg(&session.name), shell_arg(&parent));
                    }
                    _ => {}
                }
            }
        }
    }

    if missing_root
        && !printed
        && let Some(entries) = session.entry_hint()
    {
        eprintln!("{entries}");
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
