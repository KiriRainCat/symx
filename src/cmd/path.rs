use {
    crate::symbol::{Package, Resolved, Session},
    anyhow::{Result, ensure},
    std::io::{self, Write},
    tsrs_ast::{Node, get_source_file_of_node},
    tsrs_core::P,
    tsrs_scanner::{get_ecma_line_of_position, get_token_pos_of_node},
};

fn location(s: &Session, node: P<Node>) -> Option<String> {
    let file = get_source_file_of_node(node)?;
    if s.program.get_source_file_by_path(file.path()) != Some(file) {
        return None;
    }
    node.pos().source_offset()?;

    let line = get_ecma_line_of_position(file.get(), get_token_pos_of_node(node, file, false)) + 1;
    Some(format!("{}:{line}", file.file_name()))
}

fn locations(s: &mut Session, resolved: &Resolved) -> Result<String> {
    ensure!(!resolved.instance, "expected a member after {:?}", resolved.address);
    let mut lines = Vec::new();

    for &(symbol, _) in &resolved.symbols {
        for &node in symbol.declarations() {
            if let Some(line) = location(s, node)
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
    /// Target package (`pkg`, `@scope/pkg`, `pkg/subpath`).
    pkg: String,

    /// Symbols or members, including generic members such as ComponentProps<"button">.type.
    #[arg(value_name = "SYM")]
    symbols: Vec<String>,
}

pub(super) fn run(args: Args) -> Result<bool> {
    let package = Package::locate(&args.pkg)?;

    if args.symbols.is_empty() {
        writeln!(io::stdout(), "{}", package.directory())?;
        return Ok(true);
    }

    super::batch(package, args.symbols, locations)
}
