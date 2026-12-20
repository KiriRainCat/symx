use {
    crate::{
        compiler::Session,
        docs, print,
        resolve::{Resolved, variable_kind},
    },
    anyhow::{Result, ensure},
    std::collections::HashSet,
    tsrs_ast::{Kind, ModifierFlags, Node, Symbol, SymbolFlags as F, get_source_file_of_node},
    tsrs_core::P,
};

pub fn read(s: &mut Session, resolved: &Resolved) -> Result<String> {
    let name = resolved.address.rsplit('.').next().unwrap();
    let name = if name == "default" {
        resolved.symbols[0].name()
    } else {
        name
    };
    let mut sections = Vec::new();
    let mut members = Vec::new();
    let mut seen = HashSet::new();
    for &symbol in &resolved.symbols {
        sections.extend(declarations(s, symbol, name, true));
        for child in children(s, symbol) {
            let real = s.checker.skip_alias(child);
            if seen.insert(child.name()) {
                members.extend(declarations(s, real, child.name(), false));
            }
        }
    }
    if !members.is_empty() {
        sections.push(format!("namespace {name} {{\n{}\n}}", print::indent(&members.join("\n"))));
    }
    ensure!(!sections.is_empty(), "no declaration for {:?}", resolved.address);
    let mut output = String::new();
    if resolved.address.contains('.') {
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

fn declarations(s: &mut Session, symbol: P<Symbol>, name: &str, expand: bool) -> Vec<String> {
    let flags = symbol.flags();
    let nodes = symbol.declarations();
    let Some(&first) = nodes.first() else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    let context = symbol.value_declaration().unwrap_or(first);
    if flags.intersects(F::Class | F::Enum) {
        if get_source_file_of_node(context).is_some_and(|file| file.is_declaration_file()) {
            parts.push(print::block(s, context));
        } else {
            parts.push(s.checker.expand_symbol_for_hover(symbol, flags, None));
        }
    } else if flags.intersects(F::Function | F::Variable | F::Property | F::Method | F::Accessor | F::EnumMember) {
        parts.push(value(s, symbol, context, name));
    }
    if flags.intersects(F::Interface) {
        parts.push(print::interface(s, symbol, name));
    }
    if let Some(&alias) = nodes.iter().find(|n| n.kind() == Kind::TypeAliasDeclaration) {
        parts.push(print::alias(s, alias, name));
        if expand && let Some(target) = alias_target(s, symbol, alias) {
            parts.extend(declarations(s, target, target.name(), false));
        }
    }
    if !expand && parts.is_empty() && flags.intersects(F::Module) {
        parts.push(format!("namespace {name} {{}}"));
    }
    if let Some(head) = parts.first_mut()
        && let Some(doc) = nodes.iter().find_map(|&n| docs::raw(n))
    {
        head.insert(0, '\n');
        head.insert_str(0, &doc);
    }
    parts
}

/// Use the written target for generic aliases and the evaluated type for utilities like ComponentProps.
fn alias_target(s: &mut Session, symbol: P<Symbol>, node: P<Node>) -> Option<P<Symbol>> {
    let rhs = node.as_type_alias_declaration().type_()?;
    if rhs.kind() != Kind::TypeReference {
        return None;
    }
    let direct = s.checker.get_symbol_at_location_exported(rhs.as_type_reference_node().type_name()).map(|sym| s.checker.skip_alias(sym));
    let ty = s.checker.get_declared_type_of_symbol_exported(symbol);
    let alias = ty.alias().and_then(|a| a.symbol());
    let named = [direct, alias, ty.symbol()].into_iter().flatten().find(|&target| {
        target != symbol
            && target.flags().intersects(F::Interface | F::TypeAlias)
            && target.declarations().iter().any(|&n| get_source_file_of_node(n).is_some_and(|file| s.owns(file.file_name())))
    });
    if named.is_some() || !ty.is_intersection() {
        return named;
    }

    // Flattened intersections can still point back to a local `type Props = Base & { ... }`.
    let mut owners = ty
        .types()
        .iter()
        .filter_map(|part| part.symbol())
        .flat_map(|part| part.declarations())
        .filter_map(|&part| intersection_owner(s, part))
        .filter(|&owner| owner != symbol);
    let first = owners.next()?;
    owners.all(|owner| owner == first).then_some(first)
}

fn intersection_owner(s: &mut Session, part: P<Node>) -> Option<P<Symbol>> {
    if part.kind() != Kind::TypeLiteral || !s.owns(get_source_file_of_node(part)?.file_name()) {
        return None;
    }
    let intersection = part.parent().filter(|n| n.kind() == Kind::IntersectionType)?;
    let alias = intersection.parent().filter(|n| n.kind() == Kind::TypeAliasDeclaration)?;
    s.checker.get_symbol_of_declaration_exported(alias)
}

fn property(s: &mut Session, symbol: P<Symbol>, node: P<Node>, name: &str) -> String {
    let ty = s.checker.get_type_of_symbol_exported(symbol);
    if node.kind() == Kind::PropertySignature
        && let Some(original) = s.checker.get_symbol_of_declaration_exported(node)
        && s.checker.get_type_of_symbol_exported(original) == ty
    {
        return print::inline(s, node);
    }
    let optional = symbol.flags().intersects(F::Optional);
    let ty = if optional {
        s.checker.remove_missing_or_undefined_type_exported(ty)
    } else {
        ty
    };
    let optional = if optional { "?" } else { "" };
    let readonly = if node.modifier_flags().intersects(ModifierFlags::Readonly) {
        "readonly "
    } else {
        ""
    };
    let text = print::inferred(s, ty, node);
    format!("{readonly}{name}{optional}: {text};")
}

fn value(s: &mut Session, symbol: P<Symbol>, node: P<Node>, name: &str) -> String {
    if matches!(node.kind(), Kind::PropertySignature | Kind::PropertyDeclaration | Kind::GetAccessor | Kind::SetAccessor) {
        return property(s, symbol, node, name);
    }
    if node.kind() == Kind::EnumMember {
        return print::inline(s, node);
    }
    let ty = s.checker.get_type_of_symbol_exported(symbol);
    let signatures = s.checker.get_call_signatures(ty);
    if !signatures.is_empty() {
        let prefix = if symbol.flags().intersects(F::Method) {
            ""
        } else {
            "function "
        };
        let mut lines = Vec::new();
        let mut previous = (signatures.len() > 1).then(|| docs::raw(node)).flatten();
        for (index, &sig) in signatures.iter().enumerate() {
            if index > 0
                && let Some(doc) = sig.declaration().and_then(docs::raw)
                && previous.as_ref() != Some(&doc)
            {
                previous = Some(doc.clone());
                lines.push(doc);
            }
            lines.push(format!("{prefix}{name}{};", print::signature(s, sig, node)));
        }
        return lines.join("\n");
    }
    let text = match node.type_node() {
        Some(annotation) => print::inline(s, annotation),
        None => print::inferred(s, ty, node),
    };
    format!("{} {name}: {text};", variable_kind(symbol))
}
