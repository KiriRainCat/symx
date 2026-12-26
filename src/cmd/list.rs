use {
    crate::{
        output::{summary, variable_kind},
        symbol::{Package, Session, imports, member_names, resolve},
    },
    anyhow::Result,
    std::io::{self, Write},
    tsrs_ast::{Symbol, SymbolFlags as F, get_source_file_of_node},
    tsrs_core::P,
};

struct Export {
    kind: &'static str,
    name: &'static str,
    summary: Option<String>,
}

fn kind(s: &mut Session, sym: P<Symbol>) -> &'static str {
    let flags = sym.flags();

    if flags.intersects(F::Class) {
        return "class";
    }

    if flags.intersects(F::Enum) {
        return "enum";
    }

    if flags.intersects(F::Function) {
        return "function";
    }

    if flags.intersects(F::Variable) {
        let ty = s.checker.get_type_of_symbol_exported(sym);
        if !s.checker.get_call_signatures(ty).is_empty() {
            return "function";
        }
        return variable_kind(sym);
    }

    if flags.intersects(F::Module) {
        return "namespace";
    }

    if flags.intersects(F::Interface) {
        return "interface";
    }

    if flags.intersects(F::TypeAlias) {
        return "type";
    }

    "export"
}

fn list(s: &mut Session) -> String {
    let mut exports = s.checker.get_exports_of_module_exported(s.module);

    if let Some(default) = s.module.exports().and_then(|table| table.lookup("export=")) {
        exports.push(default);
    }

    let mut rows: Vec<_> = exports
        .into_iter()
        .map(|symbol| {
            let name = match symbol.name() {
                "export=" => "default",
                name => name,
            };
            let real = s.checker.skip_alias(symbol);
            let nodes = real.declarations();
            let foreign = nodes.first().and_then(|&n| get_source_file_of_node(n)).is_some_and(|file| !s.owns(file.file_name()));
            if foreign || nodes.is_empty() {
                return Export { kind: "export", name, summary: imports::origin(s, symbol).map(|source| format!("from {source}")) };
            }
            let summary = nodes.iter().copied().find_map(summary);
            Export { kind: kind(s, real), name, summary }
        })
        .collect();

    rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.name));

    let kind_width = rows.iter().map(|r| r.kind.len()).max().unwrap_or(0);
    let width = rows.iter().map(|r| r.name.chars().count()).max().unwrap_or(0).min(32);

    rows.into_iter()
        .map(|Export { kind, name, summary }| match summary {
            Some(text) => format!("{kind:<kind_width$}  {name:<width$}  {text}"),
            None => format!("{kind:<kind_width$}  {name}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(clap::Args)]
pub(super) struct Args {
    /// Target package (`pkg`, `@scope/pkg`, `pkg/subpath`).
    pkg: String,

    /// List direct member names of a symbol, nested member or generic instance.
    #[arg(value_name = "SYM", conflicts_with = "entries")]
    symbol: Option<String>,

    /// List package entry points instead of exported symbols.
    #[arg(long)]
    entries: bool,
}

pub(super) fn run(args: Args) -> Result<bool> {
    if args.entries {
        let entries = Package::entries(&args.pkg)?;
        writeln!(io::stdout(), "{}", entries.join("\n"))?;
        return Ok(true);
    }
    let mut session = Session::open(Package::locate(&args.pkg)?, args.symbol.as_slice())?;
    if let Some(symbol) = args.symbol {
        return super::batch(vec![symbol], |address| {
            let resolved = resolve(&mut session, address)?;
            let mut names = member_names(&mut session, &resolved);
            names.sort_by_cached_key(|&name| (name.to_lowercase(), name));
            names.dedup();
            Ok(names.join("\n"))
        });
    }
    writeln!(io::stdout(), "{}", list(&mut session))?;
    Ok(true)
}
