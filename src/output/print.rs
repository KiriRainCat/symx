use {
    crate::symbol::{Session, imports},
    std::cell::RefCell,
    tsrs_ast::{Kind, Node, get_source_file_of_node},
    tsrs_checker::{Flags, Signature, Type, TypeFormatFlags, VerbosityContext, new_node_builder_ex},
    tsrs_core::P,
    tsrs_printer::{EmitFlags, PrinterOptions, get_single_line_string_writer, new_emit_context, new_printer, new_text_writer},
};

pub fn indent(text: &str) -> String {
    text.lines().map(|line| if line.is_empty() { String::new() } else { format!("  {line}") }).collect::<Vec<_>>().join("\n")
}

enum Input {
    Source(P<Node>),
    Inferred(P<Type>),
    Signature(P<Signature>),
}

/// Keep the builder's identifier bindings when qualifying synthesized nodes.
fn emit(s: &mut Session, input: Input, context: P<Node>, inline: bool) -> String {
    let emit = new_emit_context();
    let bindings = P::new(RefCell::new(Default::default()));
    let builder = new_node_builder_ex(&s.checker, emit, Some(bindings));
    let flags = Flags::NoTruncation | Flags::IgnoreErrors | Flags::UseAliasDefinedOutsideCurrentScope;

    let node = match input {
        Input::Source(node) => Some(node),
        Input::Inferred(ty) => builder.type_to_type_node(&mut s.checker, ty, Some(context), flags, Default::default(), None),
        Input::Signature(sig) => builder.signature_to_signature_declaration(
            &mut s.checker,
            sig,
            Kind::CallSignature,
            Some(context),
            flags | Flags::WriteTypeParametersInQualifiedName,
            Default::default(),
            None,
        ),
    }
    .expect("node builder with IgnoreErrors");

    let updated = imports::qualify(s, node, emit, |root| bindings.borrow().get(&root).copied());
    if matches!(updated.kind(), Kind::ClassDeclaration | Kind::EnumDeclaration) {
        emit.add_emit_flags(updated, EmitFlags::NoLeadingComments);
    }

    let options = PrinterOptions { remove_comments: inline, only_print_js_doc_style: true, never_ascii_escape: true, ..Default::default() };
    let mut printer = new_printer(options, Default::default(), Some(emit));
    let mut writer = if inline { get_single_line_string_writer().0 } else { new_text_writer("\n", 2) };

    printer.write(updated, get_source_file_of_node(context), &mut *writer, None);
    writer.string().trim().to_string()
}

pub fn instance(s: &mut Session, ty: P<Type>, expr: &str) -> String {
    const LIMIT: usize = 1024;
    let context = s.module.declarations()[0];
    let name = expr.split_once('<').unwrap().0.trim().rsplit('.').next().unwrap();
    let result = ty.alias().and_then(|alias| alias.symbol()).or_else(|| ty.symbol());
    if result.is_some_and(|symbol| symbol.name() == name) {
        let verbosity = P::new(VerbosityContext::default());
        verbosity.level.set(1);
        verbosity.max_truncation_length.set(LIMIT);
        let expanded = s.checker.type_to_string_ex_exported(ty, Some(context), TypeFormatFlags::InTypeAlias, Some(verbosity));
        if !verbosity.truncated.get() && expanded.len() <= LIMIT && !expanded.contains("node_modules/") {
            return expanded;
        }
    }
    let text = inferred(s, ty, context);
    if text.len() > LIMIT || text.contains("node_modules/") {
        return s.checker.type_to_string_exported(ty);
    }
    text
}

pub(super) fn signature(s: &mut Session, sig: P<Signature>, context: P<Node>) -> String {
    emit(s, Input::Signature(sig), context, true).trim_end_matches(';').to_owned()
}

pub(super) fn inferred(s: &mut Session, ty: P<Type>, context: P<Node>) -> String {
    emit(s, Input::Inferred(ty), context, true)
}

pub(super) fn inline(s: &mut Session, node: P<Node>) -> String {
    emit(s, Input::Source(node), node, true)
}

pub(super) fn block(s: &mut Session, node: P<Node>) -> String {
    emit(s, Input::Source(node), node, false)
}
