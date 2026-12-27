use {
    super::{Session, exports},
    anyhow::{Context as _, Result, bail, ensure},
    tsrs_ast::{Kind, SourceFileParseOptions, Symbol, get_locals},
    tsrs_compiler::Context,
    tsrs_core::{P, ScriptKind, tspath::Path},
};

pub(super) fn split(address: &str) -> Option<(&str, &str)> {
    if !address.contains('<') {
        return None;
    }
    Some(address.split_at(address.rfind('>').map_or(address.len(), |i| i + 1)))
}

pub(super) fn instance(s: &mut Session, expr: &str) -> Result<P<Symbol>, String> {
    if let Some(result) = s.queries.get(expr) {
        return result.clone();
    }

    // The checker stores diagnostics by file, so each expression needs its own path.
    let name = format!("/query-{}.mts", s.queries.len());
    let result = check(s, expr, name).map_err(|e| e.to_string());
    s.queries.insert(expr.to_owned(), result.clone());
    result
}

fn check(s: &mut Session, expr: &str, name: String) -> Result<P<Symbol>> {
    ensure!(expr.ends_with('>') && !expr.contains(['\r', '\n']), "invalid generic expression");
    let options = SourceFileParseOptions { file_name: name.clone(), path: Path::new(name), ..Default::default() };
    let file = tsrs_parser::parse_source_file_owned(options, format!("export declare const __symx: {expr};"), ScriptKind::TS);
    if let Some(error) = file.diagnostics().first() {
        bail!("{}", error.localize());
    }
    ensure!(file.imports().is_empty(), "import types are not supported in generic expressions");
    let [stmt] = file.as_node().statements() else { bail!("expected one generic expression") };
    let decls = stmt.as_variable_statement().declaration_list().as_variable_declaration_list().declarations();
    let [decl] = decls.nodes() else { bail!("expected one generic expression") };
    let ty = decl.type_node().context("expected a generic type")?;
    ensure!(ty.kind() == Kind::TypeReference && !ty.type_arguments().is_empty() && decl.initializer().is_none(), "expected a generic type");

    // Make entry exports visible only in this query. The checker resolves globals and nested scopes.
    tsrs_binder::bind_source_file(file);
    let locals = get_locals(file.as_node());
    for (name, symbol) in exports(s) {
        locals.set(name, symbol);
    }

    let diagnostics = s.checker.get_diagnostics_exported(&Context::default(), file);
    if let Some(error) = file.bind_diagnostics().first().or(diagnostics.first()) {
        bail!("TS{} {}", error.code(), error.localize());
    }
    decl.symbol().context("cannot bind type expression")
}
