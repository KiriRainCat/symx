use {
    crate::{
        compiler::Session,
        list::list,
        package::Package,
        read::read,
        resolve::{locations, resolve},
    },
    anyhow::Result,
    clap::Parser,
    std::io::{self, Write},
};

#[derive(Parser)]
#[command(version, about)]
enum Command {
    /// List the public exports of a package.
    List { pkg: String },

    /// Show declarations for one or more symbols.
    Read {
        pkg: String,
        /// Symbol names or dotted paths such as Button.Props.
        #[arg(required = true, value_name = "symbol")]
        symbols: Vec<String>,
    },

    /// Print the package directory or the locations of the specified symbols.
    Path {
        pkg: String,
        /// Symbol names or dotted paths such as Button.Props.
        #[arg(value_name = "symbol")]
        symbols: Vec<String>,
    },
}

/// Returns false if any requested symbol failed.
pub fn run() -> Result<bool> {
    let command = Command::parse();
    let mut stdout = io::stdout().lock();

    match command {
        Command::List { pkg } => {
            let mut session = Session::open(Package::locate(&pkg)?)?;
            writeln!(stdout, "{}", list(&mut session))?;
        }
        Command::Read { pkg, symbols } => {
            let mut session = Session::open(Package::locate(&pkg)?)?;
            return batch(&mut stdout, symbols, |symbol| {
                let resolved = resolve(&mut session, symbol)?;
                read(&mut session, &resolved)
            });
        }
        Command::Path { pkg, symbols } => {
            let package = Package::locate(&pkg)?;
            if symbols.is_empty() {
                writeln!(stdout, "{}", package.directory())?;
            } else {
                let mut session = Session::open(package)?;
                return batch(&mut stdout, symbols, |symbol| locations(&resolve(&mut session, symbol)?));
            }
        }
    }
    Ok(true)
}

fn batch(stdout: &mut impl Write, symbols: Vec<String>, mut render: impl FnMut(&str) -> Result<String>) -> Result<bool> {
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
