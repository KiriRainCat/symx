use {
    crate::{compiler::Session, docs, reference, resolve::variable_kind},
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

pub fn list(s: &mut Session) -> String {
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
                return Export { kind: "export", name, summary: reference::origin(s, symbol).map(|source| format!("from {source}")) };
            }
            let summary = nodes.iter().find_map(|&node| docs::summary(node));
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
