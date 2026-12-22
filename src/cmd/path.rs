use {
    crate::symbol::{Package, Resolved, Session, resolve},
    anyhow::{Result, ensure},
    std::io::{self, Write},
    tsrs_ast::{Node, get_source_file_of_node},
    tsrs_core::P,
    tsrs_scanner::{get_ecma_line_of_position, get_token_pos_of_node},
};

fn location(node: P<Node>) -> Option<String> {
    let file = get_source_file_of_node(node)?;
    node.pos().source_offset()?;

    let line = get_ecma_line_of_position(file.get(), get_token_pos_of_node(node, file, false)) + 1;
    Some(format!("{}:{line}", file.file_name()))
}

fn locations(resolved: &Resolved) -> Result<String> {
    let mut lines = Vec::new();

    for &symbol in &resolved.symbols {
        for &node in symbol.declarations() {
            if let Some(line) = location(node)
                && !lines.contains(&line)
            {
                lines.push(line);
            }
        }
    }

    ensure!(!lines.is_empty(), "no source location for {:?}", resolved.address);
    Ok(lines.join("\n"))
}

#[derive(clap::Args)]
pub(super) struct Args {
    /// Target package (`pkg`, `@scope/pkg`, `pkg/subpath`) or a local path.
    pkg: String,

    /// Symbol names or dotted paths such as Button.Props.
    #[arg(value_name = "SYM")]
    symbols: Vec<String>,
}

pub(super) fn run(args: Args) -> Result<bool> {
    let package = Package::locate(&args.pkg)?;

    if args.symbols.is_empty() {
        writeln!(io::stdout(), "{}", package.directory())?;
        return Ok(true);
    }

    let mut session = Session::open(package)?;
    super::batch(args.symbols, |address| locations(&resolve(&mut session, address)?))
}
