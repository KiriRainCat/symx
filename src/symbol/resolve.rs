use {
    super::{Session, generic, imports, package::subpath_hint},
    anyhow::{Result, anyhow, bail, ensure},
    std::{collections::BTreeSet, fmt},
    tsrs_ast::{Symbol, SymbolFlags as Flags},
    tsrs_checker::{Type, is_known_symbol},
    tsrs_core::P,
};

pub struct Resolved<'a> {
    pub address: &'a str,
    pub exported: bool,
    pub instance: bool,
    // Only the property of a callable value is attached, not its same-name namespace.
    pub symbols: Vec<(P<Symbol>, bool)>,
}

pub fn resolve<'a>(s: &mut Session, address: &'a str) -> Result<Resolved<'a>> {
    let (root, tail) = generic::split(address).unwrap_or_else(|| address.split_at(address.find('.').unwrap_or(address.len())));
    ensure!(!root.is_empty() && (tail.is_empty() || tail.starts_with('.')), "invalid symbol address {address:?}");
    let (symbol, exported) = if root.contains('<') {
        let instance = generic::instance(s, root).map_err(|e| anyhow!("{address}: {e}"))?;
        (instance, true)
    } else {
        root_symbol(s, root)?
    };
    let mut symbols = vec![(symbol, false)];
    let mut parent_len = root.len();
    for part in tail.split('.').skip(1) {
        ensure!(!part.is_empty(), "invalid symbol address {address:?}");
        let mut next = Vec::new();
        for (sym, _) in symbols {
            for (member, attached) in members_named(s, sym, part).into_iter().flatten() {
                let member = s.checker.skip_alias(member);
                if !next.iter().any(|&(seen, _)| seen == member) {
                    next.push((member, attached));
                }
            }
        }
        if next.is_empty() {
            let parent = &address[..parent_len];
            return Err(anyhow!(Missing::Member { name: part.into(), parent: parent.into(), package: s.package.name.clone() }));
        }
        parent_len += 1 + part.len();
        symbols = next;
    }
    Ok(Resolved { address, exported, instance: tail.is_empty() && root.contains('<'), symbols })
}

#[derive(Debug)]
pub enum Missing {
    Symbol { name: String, package: String, hint: Option<String> },
    Member { name: String, parent: String, package: String },
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Symbol { name, package, .. } => write!(f, "symbol {name:?} not found in {package}"),
            Self::Member { name, parent, package } => write!(f, "member {name:?} not found on {parent:?} in {package}"),
        }
    }
}

fn root_symbol(s: &mut Session, root: &str) -> Result<(P<Symbol>, bool)> {
    let mut export = s.checker.try_get_member_in_module_exports_and_properties(root, s.module);
    if root == "default" && export.is_none() {
        export = s.module.exports().and_then(|table| table.lookup("export="));
    }
    let symbol = match export {
        Some(sym) => {
            let target = s.checker.skip_alias(sym);
            if target.declarations().is_empty()
                && let Some(source) = imports::origin(s, sym)
            {
                bail!("cannot resolve {root:?} re-exported from {source:?} in {}", s.package.name);
            }
            target
        }
        None => local(s, root)?.ok_or_else(|| {
            let scope = s.program.get_package_json_info(&format!("{}/package.json", s.package.root));
            anyhow!(Missing::Symbol { name: root.into(), package: s.package.name.clone(), hint: subpath_hint(&s.package.name, scope) })
        })?,
    };
    Ok((symbol, export.is_some()))
}

fn member_types(s: &mut Session, sym: P<Symbol>) -> [Option<P<Type>>; 2] {
    let c = &mut s.checker;
    let flags = sym.flags();
    let value = flags.intersects(Flags::Value).then(|| {
        let ty = c.get_type_of_symbol_exported(sym);
        c.get_non_nullable_type(ty)
    });
    let declared = flags.intersects(Flags::Type).then(|| {
        let ty = c.get_declared_type_of_symbol_exported(sym);
        c.get_non_nullable_type(ty)
    });
    [value, declared]
}

fn members_named(s: &mut Session, sym: P<Symbol>, name: &str) -> [Option<(P<Symbol>, bool)>; 3] {
    let [value, declared] = member_types(s, sym);
    let c = &mut s.checker;
    let value = value.and_then(|ty| {
        let member = c.get_property_of_type_exported(ty, name)?;
        Some((member, !c.get_call_signatures(ty).is_empty()))
    });
    let module = if sym.flags().intersects(Flags::Module) { c.try_get_member_in_module_exports(name, sym) } else { None };
    let declared = declared.and_then(|ty| c.get_property_of_type_exported(ty, name));
    [value, module.map(|m| (m, false)), declared.map(|m| (m, false))]
}

pub fn member_names(s: &mut Session, resolved: &Resolved) -> Vec<&'static str> {
    let mut members = Vec::new();
    for &(sym, _) in &resolved.symbols {
        for ty in member_types(s, sym).into_iter().flatten() {
            members.extend_from_slice(s.checker.get_properties_of_type_exported(ty));
        }
        if sym.flags().intersects(Flags::Module) {
            members.extend(s.checker.get_exports_of_module_exported(sym));
        }
    }
    // Only emit names that fit a single segment of a dotted query.
    let generic = resolved.address.contains('<');
    members
        .into_iter()
        .filter(|&m| !is_known_symbol(m))
        .map(|m| m.name())
        .filter(|name| !name.is_empty() && !name.contains(['.', '\r', '\n', '\0']) && !name.contains(if generic { '>' } else { '<' }))
        .collect()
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
        files.insert(file.file_name()[s.package.root.len() + 1..].to_owned());
    }
    if files.len() > 1 {
        bail!("ambiguous symbol {name:?} in {}:\n  {}", s.package.name, files.into_iter().collect::<Vec<_>>().join("\n  "));
    }
    Ok(found)
}
