use {
    crate::{compiler::Session, docs, reference},
    std::cell::RefCell,
    tsrs_ast::{Kind, Node, Symbol, get_source_file_of_node},
    tsrs_checker::{Flags, Signature, Type, new_node_builder_ex},
    tsrs_core::P,
    tsrs_printer::{EmitFlags, PrinterOptions, get_single_line_string_writer, new_emit_context, new_printer, new_text_writer},
};

pub fn indent(text: &str) -> String {
    text.lines()
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("  {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn documented(node: P<Node>, text: String) -> String {
    match docs::raw(node) {
        Some(doc) => format!("{doc}\n{text}"),
        None => text,
    }
}

enum Input {
    Source(P<Node>),
    Signature(P<Signature>),
    Inferred(P<Type>),
}

/// Keep the builder's identifier bindings when qualifying synthesized nodes.
fn emit(s: &mut Session, input: Input, context: P<Node>, inline: bool) -> String {
    let emit = new_emit_context();
    let bindings = P::new(RefCell::new(Default::default()));
    let builder = new_node_builder_ex(&s.checker, emit, Some(bindings));
    let flags = Flags::NoTruncation | Flags::IgnoreErrors | Flags::UseAliasDefinedOutsideCurrentScope;
    let node = match input {
        Input::Source(node) => Some(node),
        Input::Signature(sig) => builder.signature_to_signature_declaration(
            &mut s.checker,
            sig,
            Kind::CallSignature,
            Some(context),
            flags | Flags::WriteTypeParametersInQualifiedName,
            Default::default(),
            None,
        ),
        Input::Inferred(ty) => builder.type_to_type_node(&mut s.checker, ty, Some(context), flags, Default::default(), None),
    }
    .expect("node builder with IgnoreErrors");
    let updated = reference::qualify(s, node, emit, |root| bindings.borrow().get(&root).copied());
    if matches!(updated.kind(), Kind::ClassDeclaration | Kind::EnumDeclaration) {
        emit.add_emit_flags(updated, EmitFlags::NoLeadingComments);
    }
    let options = PrinterOptions { remove_comments: inline, only_print_js_doc_style: true, never_ascii_escape: true, ..Default::default() };
    let mut printer = new_printer(options, Default::default(), Some(emit));
    let mut writer = if inline {
        get_single_line_string_writer().0
    } else {
        new_text_writer("\n", 2)
    };
    printer.write(updated, get_source_file_of_node(context), &mut *writer, None);
    writer.string().trim().to_string()
}

pub fn signature(s: &mut Session, sig: P<Signature>, context: P<Node>) -> String {
    emit(s, Input::Signature(sig), context, true).trim_end_matches(';').to_owned()
}

pub fn inferred(s: &mut Session, ty: P<Type>, context: P<Node>) -> String {
    emit(s, Input::Inferred(ty), context, true)
}

pub fn inline(s: &mut Session, node: P<Node>) -> String {
    emit(s, Input::Source(node), node, true)
}

pub fn block(s: &mut Session, node: P<Node>) -> String {
    emit(s, Input::Source(node), node, false)
}

fn parameters(s: &mut Session, node: P<Node>) -> String {
    let params = node.type_parameters();
    if params.is_empty() {
        return String::new();
    }
    let names = params.iter().map(|&n| inline(s, n)).collect::<Vec<_>>();
    format!("<{}>", names.join(", "))
}

pub fn alias(s: &mut Session, node: P<Node>, name: &str) -> String {
    let params = parameters(s, node);
    let ty = node.as_type_alias_declaration().type_().unwrap();
    let body = emit(s, Input::Source(ty), node, false);
    format!("type {name}{params} = {body};")
}

// An import type is legal in an intersection but cannot appear directly after 'extends'.
pub fn interface(s: &mut Session, symbol: P<Symbol>, name: &str) -> String {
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
                    bases.push(inline(s, base));
                }
            }
        }
        for &field in interface.members().nodes() {
            fields.push(documented(field, inline(s, field)));
        }
    }
    let body = if fields.is_empty() {
        "{}".into()
    } else {
        format!("{{\n{}\n}}", indent(&fields.join("\n")))
    };
    if bases.iter().any(|base| base.contains("import(")) {
        if !fields.is_empty() {
            bases.push(body);
        }
        format!("type {name}{params} = {};", bases.join(" & "))
    } else {
        let extends = if bases.is_empty() {
            String::new()
        } else {
            format!(" extends {}", bases.join(", "))
        };
        format!("interface {name}{params}{extends} {body}")
    }
}
