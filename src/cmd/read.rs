use {
    crate::{
        output::{declarations, indent, instance, member},
        symbol::{Package, Resolved, Session, resolve},
    },
    anyhow::{Result, ensure},
    std::collections::HashSet,
    tsrs_ast::{Kind, Symbol, SymbolFlags as F, get_source_file_of_node},
    tsrs_checker::Type,
    tsrs_core::P,
};

fn read(s: &mut Session, resolved: &Resolved, batch: bool) -> Result<String> {
    let (primary, _) = resolved.symbols[0];
    if resolved.instance {
        let ty = s.checker.get_type_of_symbol_exported(primary);
        return Ok(format!("// {}\n{}", resolved.address, instance(s, ty, resolved.address)));
    }
    let name = resolved.address.rsplit('.').next().unwrap();
    let name = if name == "default" { primary.name() } else { name };

    let mut sections = Vec::new();
    let mut members = Vec::new();
    let mut seen = HashSet::new();

    for &(symbol, attached) in &resolved.symbols {
        sections.extend(declarations(s, symbol, name, attached));

        for target in alias_targets(s, symbol) {
            sections.extend(declarations(s, target, target.name(), false));
        }

        for child in children(s, symbol) {
            if seen.insert(child.name()) {
                members.extend(member(s, child));
            }
        }
    }

    if !members.is_empty() {
        sections.push(format!("namespace {name} {{\n{}\n}}", indent(&members.join("\n"))));
    }

    ensure!(!sections.is_empty(), "no declaration for {:?}", resolved.address);
    let mut output = String::new();

    if batch || resolved.address.contains('.') {
        output.push_str(&format!("// {}\n", resolved.address));
    }

    if !resolved.exported {
        output.push_str(&format!("// not exported from {}\n", s.name));
    }

    output.push_str(&sections.join("\n\n"));
    Ok(output)
}

fn children(s: &mut Session, symbol: P<Symbol>) -> Vec<P<Symbol>> {
    let flags = symbol.flags();
    let mut items = Vec::new();

    if flags.intersects(F::Variable | F::Function | F::Property) {
        let ty = s.checker.get_type_of_symbol_exported(symbol);
        if !s.checker.get_call_signatures(ty).is_empty() {
            for &prop in s.checker.get_properties_of_type_exported(ty) {
                if let Some(&node) = prop.declarations().first()
                    && get_source_file_of_node(node).is_some_and(|f| s.owns(f.file_name()))
                {
                    items.push(prop);
                }
            }
        }
    }

    if flags.intersects(F::Module) {
        items.extend(s.checker.get_exports_of_module_exported(symbol));
    }

    items
}

/// Use the written target for generic aliases and the evaluated type for utilities like ComponentProps.
fn alias_targets(s: &mut Session, symbol: P<Symbol>) -> Vec<P<Symbol>> {
    let Some(node) = symbol.declarations().iter().find(|node| node.kind() == Kind::TypeAliasDeclaration) else {
        return Vec::new();
    };
    let rhs = node.as_type_alias_declaration().type_().unwrap();
    if rhs.kind() != Kind::TypeReference {
        return Vec::new();
    }

    let direct = s.checker.get_symbol_at_location_exported(rhs.as_type_reference_node().type_name()).map(|sym| s.checker.skip_alias(sym));
    let ty = s.checker.get_declared_type_of_symbol_exported(symbol);
    let named = |s: &Session, ty: P<Type>, direct| {
        let alias = ty.alias().and_then(|a| a.symbol());
        [direct, alias, ty.symbol()].into_iter().flatten().find(|&target| {
            target != symbol
                && target.flags().intersects(F::Interface | F::TypeAlias)
                && target.declarations().iter().any(|&n| get_source_file_of_node(n).is_some_and(|file| s.owns(file.file_name())))
        })
    };
    if let Some(target) = named(s, ty, direct) {
        return vec![target];
    }

    let mut targets = Vec::new();
    if ty.is_intersection() {
        for &part in ty.types() {
            let target = named(s, part, None).or_else(|| intersection_owner(s, part.symbol()?));
            if let Some(target) = target
                && !targets.contains(&target)
            {
                targets.push(target);
            }
        }
    }
    targets
}

// Flattened intersections can still point back to a local `type Props = Base & { ... }`.
fn intersection_owner(s: &mut Session, symbol: P<Symbol>) -> Option<P<Symbol>> {
    let part = symbol.declarations().first()?;
    if part.kind() != Kind::TypeLiteral || !s.owns(get_source_file_of_node(*part)?.file_name()) {
        return None;
    }

    let intersection = part.parent().filter(|n| n.kind() == Kind::IntersectionType)?;
    let alias = intersection.parent().filter(|n| n.kind() == Kind::TypeAliasDeclaration)?;

    s.checker.get_symbol_of_declaration_exported(alias)
}

#[derive(clap::Args)]
pub(super) struct Args {
    /// Target package (`pkg`, `@scope/pkg`, `pkg/subpath`).
    pkg: String,

    /// Symbols, generic types or members such as Button.Props or ComponentProps<"button">.type.
    #[arg(required = true, value_name = "SYM")]
    symbols: Vec<String>,
}

pub(super) fn run(args: Args) -> Result<bool> {
    let mut session = Session::open(Package::locate(&args.pkg)?, &args.symbols)?;
    let batch = args.symbols.len() > 1;
    super::batch(args.symbols, |address| {
        let resolved = resolve(&mut session, address)?;
        read(&mut session, &resolved, batch)
    })
}
