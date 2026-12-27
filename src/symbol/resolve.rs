use {
    super::{Session, generic, imports},
    anyhow::{Result, anyhow, bail, ensure},
    std::{collections::BTreeSet, fmt},
    tsrs_ast::{CheckFlags, Symbol, SymbolFlags as Flags},
    tsrs_checker::{Type, is_known_symbol},
    tsrs_core::{P, get_spelling_suggestion_for_strings},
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
    let mut resolved =
        Resolved { address: root, exported, instance: tail.is_empty() && root.contains('<'), symbols: vec![(symbol, false)] };
    for part in tail.split('.').skip(1) {
        ensure!(!part.is_empty(), "invalid symbol address {address:?}");
        let mut next = Vec::new();
        for &(sym, _) in &resolved.symbols {
            for (member, attached) in members_named(s, sym, part).into_iter().flatten() {
                let member = s.checker.skip_alias(member);
                if !next.iter().any(|&(seen, _)| seen == member) {
                    next.push((member, attached));
                }
            }
        }
        if next.is_empty() {
            let reason = if partial_member(s, &resolved, part) {
                Reason::Partial
            } else {
                Reason::NotFound(suggest(part, member_names(s, &resolved)))
            };
            return Err(anyhow!(Missing { name: part.into(), parent: Some(resolved.address.into()), package: s.name.clone(), reason }));
        }
        resolved.address = &address[..resolved.address.len() + 1 + part.len()];
        resolved.symbols = next;
    }
    Ok(resolved)
}

fn suggest(name: &str, candidates: impl IntoIterator<Item = &'static str>) -> Option<&'static str> {
    let candidate = get_spelling_suggestion_for_strings(name, candidates)?;
    if name.eq_ignore_ascii_case(candidate) {
        return Some(candidate);
    }

    // Only accept one insertion, deletion, substitution or adjacent swap.
    let a: Vec<_> = name.chars().collect();
    let b: Vec<_> = candidate.chars().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[prefix..], &b[prefix..]);
    let typo = match (a, b) {
        ([_, rest @ ..], other) if rest == other => true,
        (other, [_, rest @ ..]) if rest == other => true,
        ([_, left @ ..], [_, right @ ..]) if left == right => true,
        ([x, y, left @ ..], [u, v, right @ ..]) => x == v && y == u && left == right,
        _ => false,
    };
    typo.then_some(candidate)
}

#[derive(Debug)]
pub enum Reason {
    NotFound(Option<&'static str>),
    Partial,
}

#[derive(Debug)]
pub struct Missing {
    package: String,
    pub parent: Option<String>,
    pub reason: Reason,
    name: String,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.parent {
            Some(parent) if matches!(self.reason, Reason::Partial) => {
                write!(f, "member {:?} exists only on some variants of {parent:?} in {}", self.name, self.package)?
            }
            Some(parent) => write!(f, "member {:?} not found on {parent:?} in {}", self.name, self.package)?,
            None => write!(f, "symbol {:?} not found in {}", self.name, self.package)?,
        }
        if let Reason::NotFound(Some(candidate)) = self.reason {
            write!(f, ". Did you mean {candidate:?}?")?;
        }
        Ok(())
    }
}

pub fn exports(s: &mut Session) -> impl Iterator<Item = (&'static str, P<Symbol>)> + use<> {
    let mut symbols = s.checker.get_exports_of_module_exported(s.module);
    symbols.extend(s.module.exports().and_then(|table| table.lookup("export=")));
    symbols.into_iter().map(|sym| {
        let name = if sym.name() == "export=" { "default" } else { sym.name() };
        (name, sym)
    })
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
                bail!("cannot resolve {root:?} re-exported from {source:?} in {}", s.name);
            }
            target
        }
        None => local(s, root)?.ok_or_else(|| {
            let suggestion = suggest(root, exports(s).map(|(name, _)| name));
            anyhow!(Missing { name: root.into(), package: s.name.clone(), parent: None, reason: Reason::NotFound(suggestion) })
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

fn partial_member(s: &mut Session, resolved: &Resolved, name: &str) -> bool {
    resolved.symbols.iter().any(|&(sym, _)| {
        member_types(s, sym).into_iter().flatten().any(|ty| {
            ty.is_union()
                && s.checker
                    .get_union_or_intersection_property(ty, name, false)
                    .is_some_and(|prop| prop.check_flags().intersects(CheckFlags::ReadPartial))
        })
    })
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
        files.insert(file.file_name()[s.root.len() + 1..].to_owned());
    }
    if files.len() > 1 {
        bail!("ambiguous symbol {name:?} in {}:\n  {}", s.name, files.into_iter().collect::<Vec<_>>().join("\n  "));
    }
    Ok(found)
}
