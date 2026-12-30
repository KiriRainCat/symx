use {
    super::{jsdoc, print},
    crate::symbol::Session,
    tsrs_ast::{Kind, Node, NodeFlags, Symbol, SymbolFlags as F, get_source_file_of_node},
    tsrs_core::{LanguageVariant, P},
    tsrs_scanner::is_identifier_text,
};

pub fn declarations(s: &mut Session, symbol: P<Symbol>, name: &str, attached: bool) -> Vec<String> {
    let Some(&alias) = symbol.declarations().iter().find(|n| n.kind() == Kind::TypeAliasDeclaration) else {
        return own(s, symbol, name, attached, None);
    };
    let rhs = alias.type_node().unwrap();
    if rhs.kind() != Kind::TypeReference {
        return own(s, symbol, name, attached, None);
    }

    let body = parameter_type(s, alias, rhs).unwrap_or(rhs);
    let mut parts = own(s, symbol, name, attached, Some(body));
    let references = match body.kind() {
        Kind::IntersectionType => body.as_intersection_type_node().types().nodes(),
        _ => std::slice::from_ref(&body),
    };
    let mut seen = vec![symbol];
    for &reference in references {
        if reference.kind() != Kind::TypeReference {
            continue;
        }
        let ident = reference.as_type_reference_node().type_name();
        let Some(target) = s.checker.get_symbol_at_location_exported(ident) else { continue };
        let target = s.checker.skip_alias(target);
        if target.flags().intersects(F::TypeAlias | F::Interface)
            && target.name() != name
            && !seen.contains(&target)
            && target.declarations().iter().any(|&n| get_source_file_of_node(n).is_some_and(|file| s.owns(file.file_name())))
        {
            seen.push(target);
            parts.extend(own(s, target, target.name(), false, None));
        }
    }
    parts
}

// Recover the written parameter only when evaluation preserves its type identity.
fn parameter_type(s: &mut Session, alias: P<Node>, rhs: P<Node>) -> Option<P<Node>> {
    let [query] = rhs.type_arguments() else { return None };
    if query.kind() != Kind::TypeQuery || !alias.type_parameters().is_empty() {
        return None;
    }
    let c = &mut s.checker;
    let callable = c.get_type_from_type_node_exported(*query);
    let [sig] = c.get_call_signatures(callable) else { return None };
    let [param] = sig.parameters() else { return None };
    let annotation = param.value_declaration()?.type_node()?;
    if !sig.declaration()?.type_parameters().is_empty() || get_source_file_of_node(annotation) != get_source_file_of_node(rhs) {
        return None;
    }

    let actual = c.get_type_from_type_node_exported(rhs);
    if tsrs_checker::is_type_any(Some(actual)) {
        return None;
    }
    let written = c.get_type_from_type_node_exported(annotation);
    let same_parts = actual.is_intersection() && written.is_intersection() && actual.alias().is_none() && actual.types() == written.types();
    (actual == written || same_parts).then_some(annotation)
}

fn own(s: &mut Session, symbol: P<Symbol>, name: &str, attached: bool, body: Option<P<Node>>) -> Vec<String> {
    let flags = symbol.flags();
    let nodes = symbol.declarations();

    let Some(&first) = nodes.first() else {
        if flags.intersects(F::Property) {
            return vec![property(s, symbol, s.module.declarations()[0], name)];
        }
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
        parts.push(value(s, symbol, context, name, attached));
    }

    if flags.intersects(F::Interface) {
        parts.push(interface(s, symbol, name));
    }

    if let Some(&node) = nodes.iter().find(|n| n.kind() == Kind::TypeAliasDeclaration) {
        let params = parameters(s, node);
        let body = print::block(s, body.unwrap_or_else(|| node.type_node().unwrap()));
        parts.push(format!("type {name}{params} = {body};"));
    }

    if let Some(head) = parts.first_mut() {
        prepend_doc(nodes, head);
    }

    parts
}

/// Keep nested namespaces visible without expanding their contents.
pub fn member(s: &mut Session, child: P<Symbol>) -> Vec<String> {
    let symbol = s.checker.skip_alias(child);
    let mut parts = own(s, symbol, child.name(), true, None);

    if parts.is_empty() && symbol.flags().intersects(F::Module) && !symbol.declarations().is_empty() {
        let mut stub = format!("namespace {} {{}}", child.name());
        prepend_doc(symbol.declarations(), &mut stub);
        parts.push(stub);
    }

    parts
}

fn prepend_doc(nodes: &[P<Node>], text: &mut String) {
    if let Some(doc) = nodes.iter().copied().find_map(jsdoc::raw) {
        text.insert(0, '\n');
        text.insert_str(0, &doc);
    }
}

fn member_name(name: &str, optional: bool) -> String {
    let mut text = if is_identifier_text(name, LanguageVariant::Standard) { name.to_owned() } else { format!("{name:?}") };
    if optional {
        text.push('?');
    }
    text
}

fn property(s: &mut Session, symbol: P<Symbol>, node: P<Node>, name: &str) -> String {
    let ty = s.checker.get_type_of_symbol_exported(symbol);
    let optional = symbol.flags().intersects(F::Optional);
    let readonly = s.checker.is_readonly_symbol_exported(symbol);

    if node.kind() == Kind::PropertySignature
        && let Some(original) = s.checker.get_symbol_of_declaration_exported(node)
        && original.flags().intersects(F::Optional) == optional
        && s.checker.is_readonly_symbol_exported(original) == readonly
        && s.checker.get_type_of_symbol_exported(original) == ty
    {
        return print::inline(s, node);
    }

    let ty = if optional && ty.is_union() { s.checker.remove_missing_or_undefined_type_exported(ty) } else { ty };
    let readonly = if readonly { "readonly " } else { "" };
    let name = member_name(name, optional);
    let text = print::inferred(s, ty, node);
    format!("{readonly}{name}: {text};")
}

fn value(s: &mut Session, symbol: P<Symbol>, node: P<Node>, name: &str, attached: bool) -> String {
    if node.kind() == Kind::EnumMember {
        return print::inline(s, node);
    }

    let field = symbol.flags().intersects(F::Property | F::Accessor);
    let method = symbol.flags().intersects(F::Method);
    let optional = symbol.flags().intersects(F::Optional);
    if field && (!attached || optional || s.checker.is_readonly_symbol_exported(symbol)) {
        return property(s, symbol, node, name);
    }
    let ty = s.checker.get_type_of_symbol_exported(symbol);
    let callable = if method && optional { s.checker.get_non_nullable_type(ty) } else { ty };
    let signatures = s.checker.get_call_signatures(callable);

    if !signatures.is_empty() {
        let head = if method { member_name(name, optional) } else { format!("function {name}") };
        let mut lines = Vec::new();
        let mut previous = (signatures.len() > 1).then(|| jsdoc::raw(node)).flatten();

        for (index, &sig) in signatures.iter().enumerate() {
            if index > 0
                && let Some(doc) = sig.declaration().and_then(jsdoc::raw)
                && previous.as_ref() != Some(&doc)
            {
                previous = Some(doc.clone());
                lines.push(doc);
            }
            lines.push(format!("{head}{};", print::signature(s, sig, node)));
        }

        return lines.join("\n");
    }

    if field {
        return property(s, symbol, node, name);
    }

    let text = match node.type_node() {
        Some(annotation) => print::inline(s, annotation),
        None => print::inferred(s, ty, node),
    };

    format!("{} {name}: {text};", variable_kind(symbol))
}

pub fn variable_kind(sym: P<Symbol>) -> &'static str {
    if !sym.flags().intersects(F::Variable) {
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

fn parameters(s: &mut Session, node: P<Node>) -> String {
    let params = node.type_parameters();

    if params.is_empty() {
        return String::new();
    }

    let names = params.iter().map(|&n| print::inline(s, n)).collect::<Vec<_>>();
    format!("<{}>", names.join(", "))
}

// An import type is legal in an intersection but cannot appear directly after 'extends'.
fn interface(s: &mut Session, symbol: P<Symbol>, name: &str) -> String {
    let mut bases = Vec::new();
    let mut fields = Vec::new();
    let mut params = String::new();

    for &node in symbol.declarations().iter().filter(|node| node.kind() == Kind::InterfaceDeclaration) {
        if params.is_empty() {
            params = parameters(s, node);
        }

        let interface = node.as_interface_declaration();

        if let Some(clauses) = interface.heritage_clauses() {
            for &clause in clauses.nodes() {
                for &base in clause.as_heritage_clause().types().nodes() {
                    bases.push(print::inline(s, base));
                }
            }
        }

        for &field in interface.members().nodes() {
            let mut text = print::inline(s, field);
            prepend_doc(&[field], &mut text);
            fields.push(text);
        }
    }

    let body = if fields.is_empty() { "{}".into() } else { format!("{{\n{}\n}}", print::indent(&fields.join("\n"))) };

    if bases.iter().any(|base| base.contains("import(")) {
        if !fields.is_empty() {
            bases.push(body);
        }
        format!("type {name}{params} = {};", bases.join(" & "))
    } else {
        let extends = if bases.is_empty() { String::new() } else { format!(" extends {}", bases.join(", ")) };
        format!("interface {name}{params}{extends} {body}")
    }
}
