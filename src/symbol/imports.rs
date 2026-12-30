use {
    super::Session,
    std::{collections::HashMap, rc::Rc},
    tsrs_ast::{self as ast, Kind, Node, Symbol, SymbolFlags, get_source_file_of_node},
    tsrs_core::P,
    tsrs_printer::EmitContext,
};

fn specifier(node: P<Node>) -> Option<P<Node>> {
    ast::find_ancestor(node, ast::is_any_import_or_re_export).and_then(ast::get_external_module_name)
}

fn external(s: &Session, node: P<Node>) -> Option<P<Node>> {
    let source = specifier(node)?;
    if source.text().starts_with(['.', '#']) {
        return None;
    }

    let file = get_source_file_of_node(node)?;
    let target = s.program.get_resolved_module_from_module_specifier(file, source)?;

    (target.is_resolved() && !s.owns(target.resolved_file_name)).then_some(source)
}

/// Follow re-exports past local barrels, preserving the first public package path.
pub fn origin(s: &mut Session, mut symbol: P<Symbol>) -> Option<&'static str> {
    let name = symbol.name();
    let mut seen = Vec::new();

    while symbol.flags().intersects(SymbolFlags::Alias) && !seen.contains(&symbol) {
        seen.push(symbol);
        for &node in symbol.declarations() {
            if let Some(source) = external(s, node) {
                return Some(source.text());
            }
        }

        let next = s.checker.get_immediate_aliased_symbol(symbol);
        if next.is_none_or(|target| target.declarations().is_empty()) {
            // An optional dependency may be missing, but its re-export still names the module.
            return symbol.declarations().iter().find_map(|&node| specifier(node)).map(|source| source.text());
        }

        symbol = next?;
    }

    exported_from(s, name, symbol).map(|import| import.source)
}

// Star exports and inferred types may not have a named import. Verify the actual binding.
fn exported_from(s: &mut Session, name: &'static str, target: P<Symbol>) -> Option<Import> {
    let sources = s.sources.get_or_init(|| {
        s.program
            .get_source_files()
            .iter()
            .filter(|file| s.owns(file.file_name()))
            .flat_map(|file| file.imports())
            .filter_map(|source| source.parent())
            .filter(|parent| matches!(parent.kind(), Kind::ExportDeclaration | Kind::ImportDeclaration))
            .filter_map(|parent| external(s, parent))
            .collect()
    });

    for &source in sources {
        let Some(module) = s.checker.get_symbol_at_location_exported(source) else {
            continue;
        };

        if let Some(export) = s.checker.try_get_member_in_module_exports_and_properties(name, module)
            && s.checker.skip_alias(export) == target
        {
            return Some(Import { source: source.text(), name: Some(name) });
        }

        if let Some(export) = module.exports().and_then(|table| table.lookup("export="))
            && s.checker.skip_alias(export) == target
        {
            return Some(Import { source: source.text(), name: None });
        }
    }
    None
}

struct Import {
    source: &'static str,
    name: Option<&'static str>,
}

fn imported(s: &mut Session, root: P<Node>, symbol: P<Symbol>) -> Option<Import> {
    let &node = symbol.declarations().first()?;

    let Some(source) = external(s, node) else {
        let target = s.checker.skip_alias(symbol);
        let file = get_source_file_of_node(*target.declarations().first()?)?;
        if s.owns(file.file_name()) || s.program.is_source_file_default_library(file.path()) {
            return None;
        }
        return exported_from(s, root.text(), target);
    };

    let name = match node.kind() {
        Kind::ImportSpecifier => Some(node.property_name_or_name()?.text()),
        Kind::NamespaceImport => None,
        Kind::ImportClause => Some("default"),
        _ => return None,
    };

    Some(Import { source: source.text(), name })
}

fn reference(node: P<Node>) -> Option<P<Node>> {
    match node.kind() {
        Kind::TypeReference => Some(node.as_type_reference_node().type_name()),
        Kind::TypeQuery => Some(node.as_type_query_node().expr_name()),
        Kind::ExpressionWithTypeArguments => node.expression().filter(|&e| ast::is_entity_name_expression(e)),
        _ => None,
    }
}

fn qualifier(f: &ast::NodeFactory, name: P<Node>, root: Option<&'static str>) -> Option<P<Node>> {
    let (left, right) = match name.kind() {
        Kind::QualifiedName => (name.as_qualified_name().left(), name.as_qualified_name().right()),
        Kind::PropertyAccessExpression => (name.expression()?, name.name()?),
        _ => return root.map(|r| f.new_identifier(r)),
    };
    Some(match qualifier(f, left, root) {
        Some(q) => f.new_qualified_name(q, right),
        None => right,
    })
}

fn collect(s: &mut Session, node: P<Node>, binding: &impl Fn(P<Node>) -> Option<P<Symbol>>, imports: &mut HashMap<P<Node>, Import>) {
    // Class heritage requires an expression. Import types are legal only in a type position.
    if node.kind() == Kind::HeritageClause {
        return;
    }

    if let Some(name) = reference(node) {
        let root = ast::get_first_identifier(name);
        if let Some(symbol) =
            binding(root).or_else(|| get_source_file_of_node(root).and_then(|_| s.checker.get_symbol_at_location_exported(root)))
            && let Some(import) = imported(s, root, symbol)
        {
            imports.insert(node, import);
        }
    }

    node.for_each_child(&mut |child| {
        collect(s, child, binding, imports);
        false
    });
}

/// Qualify only references with a known external import, without touching literals or member names.
pub fn qualify(s: &mut Session, node: P<Node>, emit: P<EmitContext>, binding: impl Fn(P<Node>) -> Option<P<Symbol>>) -> P<Node> {
    let mut imports = HashMap::new();
    collect(s, node, &binding, &mut imports);

    if imports.is_empty() {
        return node;
    }

    let mut visitor = emit.new_node_visitor(Rc::new(move |v, original| {
        let updated = v.visit_each_child(Some(original))?;
        let Some(import) = imports.get(&original) else {
            return Some(updated);
        };

        let query = updated.kind() == Kind::TypeQuery;
        let factory = &v.factory;
        let qualifier = qualifier(factory, reference(updated)?, import.name);
        let source = factory.new_literal_type_node(factory.new_string_literal(import.source, Default::default()));
        Some(factory.new_import_type_node(query, source, None, qualifier, updated.type_argument_list()))
    }));

    visitor.visit_node(Some(node)).unwrap()
}
