use {
    super::{jsdoc, print},
    crate::symbol::Session,
    tsrs_ast::{Kind, Node, NodeFlags, Symbol, SymbolFlags as F, get_source_file_of_node},
    tsrs_core::{LanguageVariant, P},
    tsrs_scanner::is_identifier_text,
};

/// Render a symbol's own declarations, including merged types and values.
pub fn declarations(s: &mut Session, symbol: P<Symbol>, name: &str, attached: bool) -> Vec<String> {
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
        parts.push(alias(s, node, name));
    }

    if let Some(head) = parts.first_mut() {
        prepend_doc(nodes, head);
    }

    parts
}

/// Keep nested namespaces visible without expanding their contents.
pub fn member(s: &mut Session, child: P<Symbol>) -> Vec<String> {
    let symbol = s.checker.skip_alias(child);
    let mut parts = declarations(s, symbol, child.name(), true);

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
    let optional = if optional { "?" } else { "" };
    let readonly = if readonly { "readonly " } else { "" };

    let text = print::inferred(s, ty, node);
    let name = if is_identifier_text(name, LanguageVariant::Standard) { name.to_owned() } else { format!("{name:?}") };
    format!("{readonly}{name}{optional}: {text};")
}

fn value(s: &mut Session, symbol: P<Symbol>, node: P<Node>, name: &str, attached: bool) -> String {
    if node.kind() == Kind::EnumMember {
        return print::inline(s, node);
    }

    let field = symbol.flags().intersects(F::Property | F::Accessor);
    if field && (!attached || symbol.flags().intersects(F::Optional) || s.checker.is_readonly_symbol_exported(symbol)) {
        return property(s, symbol, node, name);
    }
    let ty = s.checker.get_type_of_symbol_exported(symbol);
    let signatures = s.checker.get_call_signatures(ty);

    if !signatures.is_empty() {
        let prefix = if symbol.flags().intersects(F::Method) { "" } else { "function " };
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
            lines.push(format!("{prefix}{name}{};", print::signature(s, sig, node)));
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

fn alias(s: &mut Session, node: P<Node>, name: &str) -> String {
    let params = parameters(s, node);
    let ty = node.as_type_alias_declaration().type_().unwrap();
    let body = print::block(s, ty);
    format!("type {name}{params} = {body};")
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
