use {
    super::Session,
    anyhow::{Context as _, Result, bail, ensure},
    std::{
        collections::{BTreeSet, HashMap},
        sync::Arc,
    },
    tsrs_ast::{Kind, Node, SourceFileParseOptions, Symbol},
    tsrs_compiler::Context,
    tsrs_core::{P, ScriptKind},
    tsrs_vfs::{osvfs, wrapvfs},
};

pub(super) type Queries = HashMap<String, Result<String>>;

pub(super) fn split(address: &str) -> Option<(&str, &str)> {
    if !address.contains('<') {
        return None;
    }
    Some(address.split_at(address.rfind('>').map_or(address.len(), |i| i + 1)))
}

// Only collect roots of references. Qualified names and string literals stay intact.
fn references(node: P<Node>, names: &mut BTreeSet<&'static str>) -> Result<()> {
    let mut name = match node.kind() {
        Kind::TypeReference => node.as_type_reference_node().type_name(),
        Kind::TypeQuery if node.type_arguments().is_empty() => node.as_type_query_node().expr_name(),
        Kind::UnionType => {
            for &part in node.as_union_type_node().types().nodes() {
                references(part, names)?;
            }
            return Ok(());
        }
        Kind::LiteralType
        | Kind::StringKeyword
        | Kind::NumberKeyword
        | Kind::BooleanKeyword
        | Kind::BigIntKeyword
        | Kind::AnyKeyword
        | Kind::UnknownKeyword
        | Kind::NeverKeyword
        | Kind::VoidKeyword
        | Kind::UndefinedKeyword
        | Kind::ObjectKeyword
        | Kind::SymbolKeyword => return Ok(()),
        _ => bail!("expected a type reference, primitive, literal, union or typeof reference"),
    };
    while name.kind() == Kind::QualifiedName {
        name = name.as_qualified_name().left();
    }
    ensure!(name.kind() == Kind::Identifier, "expected a public name");
    let root = name.text();
    if node.kind() == Kind::TypeQuery
        || !matches!(
            root,
            "Partial"
                | "Required"
                | "Readonly"
                | "Record"
                | "Pick"
                | "Omit"
                | "Exclude"
                | "Extract"
                | "NonNullable"
                | "Parameters"
                | "ConstructorParameters"
                | "ReturnType"
                | "InstanceType"
                | "ThisParameterType"
                | "OmitThisParameter"
                | "ThisType"
                | "Awaited"
                | "NoInfer"
                | "Uppercase"
                | "Lowercase"
                | "Capitalize"
                | "Uncapitalize"
                | "Array"
                | "ReadonlyArray"
                | "Promise"
                | "Map"
                | "Set"
                | "ReadonlyMap"
                | "ReadonlySet"
        )
    {
        names.insert(root);
    }
    for &arg in node.type_arguments() {
        references(arg, names)?;
    }
    Ok(())
}

fn source(expr: &str, entry: &str) -> Result<String> {
    ensure!(expr.ends_with('>') && !expr.contains(['\r', '\n']), "invalid generic expression");
    let file = tsrs_parser::parse_source_file_owned(
        SourceFileParseOptions { file_name: "/query.mts".into(), ..Default::default() },
        format!("type Q = {expr};"),
        ScriptKind::TS,
    );
    if let Some(error) = file.diagnostics().first() {
        bail!("{}", error.localize());
    }
    let [stmt] = file.as_node().statements() else { bail!("expected one generic expression") };
    let ty = stmt.type_node().context("expected a generic type")?;
    ensure!(ty.kind() == Kind::TypeReference && !ty.type_arguments().is_empty(), "expected a generic type");
    let mut names = BTreeSet::new();
    references(ty, &mut names)?;
    let imports = names.into_iter().collect::<Vec<_>>().join(", ");
    Ok(format!("import type {{ {imports} }} from {entry:?};\nexport declare const __symx: {expr};"))
}

// Separate source files isolate diagnostics while sharing the package's checker.
pub(super) fn prepare(addresses: &[String], entry: &str, roots: &mut Vec<String>) -> (Queries, wrapvfs::Replacements) {
    let mut files = HashMap::new();
    let mut queries = Queries::new();
    for (expr, _) in addresses.iter().filter_map(|a| split(a)) {
        queries.entry(expr.to_owned()).or_insert_with(|| {
            let text = source(expr, entry)?;
            let path = format!("{entry}.symx-{}.mts", files.len());
            files.insert(path.clone(), text);
            roots.push(path.clone());
            Ok(path)
        });
    }
    if files.is_empty() {
        return (queries, Default::default());
    }
    let sources = Arc::new(files);
    let paths = sources.clone();
    (queries, wrapvfs::Replacements {
        file_exists: Some(Box::new(move |f| paths.contains_key(f) || osvfs::fs().file_exists(f))),
        read_file: Some(Box::new(move |f| sources.get(f).cloned().or_else(|| osvfs::fs().read_file(f)))),
        ..Default::default()
    })
}

pub(super) fn instance(s: &mut Session, expr: &str) -> Result<P<Symbol>> {
    let path = s.queries[expr].as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
    let file = s.program.get_source_file(path).context("cannot load type expression")?;
    let ctx = Context::default();
    if let Some(error) = s.program.get_semantic_diagnostics_with_checker(&ctx, &mut s.checker, file).first() {
        bail!("TS{} {}", error.code(), error.localize().replace(file.imports()[0].text(), &s.package.name));
    }
    let module = s.checker.get_symbol_at_location_exported(file.as_node()).context("cannot bind type expression")?;
    s.checker.try_get_member_in_module_exports("__symx", module).context("cannot resolve type expression")
}
