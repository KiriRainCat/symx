use {
    crate::{compiler::Session, reference},
    anyhow::{Result, anyhow, bail, ensure},
    std::collections::BTreeSet,
    tsrs_ast::{Node, NodeFlags, Symbol, SymbolFlags as Flags, get_source_file_of_node},
    tsrs_core::P,
    tsrs_scanner::{get_ecma_line_of_position, get_token_pos_of_node},
};

pub struct Resolved<'a> {
    pub address: &'a str,
    pub exported: bool,
    // A callable property and its namespace can be separate symbols.
    pub symbols: Vec<P<Symbol>>,
}

pub fn resolve<'a>(s: &mut Session, address: &'a str) -> Result<Resolved<'a>> {
    ensure!(!address.split('.').any(str::is_empty), "invalid symbol address {address:?}");
    let mut parts = address.split('.');
    let root = parts.next().unwrap();
    let mut export = s.checker.try_get_member_in_module_exports_and_properties(root, s.module);
    if root == "default" && export.is_none() {
        export = s.module.exports().and_then(|table| table.lookup("export="));
    }
    let symbol = match export {
        Some(sym) => {
            let target = s.checker.skip_alias(sym);
            if target.declarations().is_empty()
                && let Some(source) = reference::origin(s, sym)
            {
                bail!("cannot resolve {root:?} re-exported from {source:?} in {}", s.name);
            }
            target
        }
        None => local(s, root)?.ok_or_else(|| anyhow!("{address:?} not found in {}", s.name))?,
    };
    let mut symbols = vec![symbol];
    for part in parts {
        let mut next = Vec::new();
        for sym in symbols {
            for member in members_named(s, sym, part).into_iter().flatten() {
                let member = s.checker.skip_alias(member);
                if !next.contains(&member) {
                    next.push(member);
                }
            }
        }
        if next.is_empty() {
            bail!("{address:?} not found in {}", s.name);
        }
        symbols = next;
    }
    Ok(Resolved { address, exported: export.is_some(), symbols })
}

fn members_named(s: &mut Session, sym: P<Symbol>, name: &str) -> [Option<P<Symbol>>; 3] {
    let c = &mut s.checker;
    let flags = sym.flags();
    let value = if flags.intersects(Flags::Value) {
        let ty = c.get_type_of_symbol_exported(sym);
        let ty = c.get_non_nullable_type(ty);
        c.get_property_of_type_exported(ty, name)
    } else {
        None
    };
    let module = if flags.intersects(Flags::Module) {
        c.try_get_member_in_module_exports(name, sym)
    } else {
        None
    };
    let declared = if flags.intersects(Flags::Type) {
        let ty = c.get_declared_type_of_symbol_exported(sym);
        let ty = c.get_non_nullable_type(ty);
        c.get_property_of_type_exported(ty, name)
    } else {
        None
    };
    [value, module, declared]
}

fn local(s: &mut Session, name: &str) -> Result<Option<P<Symbol>>> {
    let mut found = None;
    let mut files = BTreeSet::new();
    for &file in s.program.get_source_files() {
        if !s.owns(file.file_name()) {
            continue;
        }
        let Some(sym) = file.locals().and_then(|table| table.lookup(name)) else {
            continue;
        };
        if sym.flags().intersects(Flags::Alias) {
            continue;
        }
        let sym = s.checker.get_export_symbol_of_symbol(sym);
        if found == Some(sym) {
            continue;
        }
        found = Some(sym);
        files.insert(file.file_name()[s.root.len() + 1..].to_owned());
    }
    if files.len() > 1 {
        bail!("ambiguous symbol {name:?} in {}:\n  {}", s.name, files.into_iter().collect::<Vec<_>>().join("\n  "));
    }
    Ok(found)
}

pub fn locations(resolved: &Resolved) -> Result<String> {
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

fn location(node: P<Node>) -> Option<String> {
    let file = get_source_file_of_node(node)?;
    node.pos().source_offset()?;
    let line = get_ecma_line_of_position(file.get(), get_token_pos_of_node(node, file, false)) + 1;
    Some(format!("{}:{line}", file.file_name()))
}

pub fn variable_kind(sym: P<Symbol>) -> &'static str {
    if !sym.flags().intersects(Flags::Variable) {
        return "const";
    }
    let flags = sym.value_declaration().and_then(|n| n.parent()).map(|n| n.flags()).unwrap_or_default();
    if flags.intersects(NodeFlags::Const) {
        return "const";
    }
    if flags.intersects(NodeFlags::Let) {
        return "let";
    }
    "var"
}
