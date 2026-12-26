use {
    super::{Package, generic},
    anyhow::{Context as _, Result, anyhow, bail},
    std::{cell::OnceCell, sync::Arc},
    tsrs_ast::{Node, Symbol},
    tsrs_compiler::{CheckerHandle, CompilerHost, Context, Program, ProgramOptions, new_cached_fs_compiler_host, new_program},
    tsrs_core::{
        CompilerOptions, JsxEmit, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::{ComparePathsOptions, is_declaration_file_name},
    },
    tsrs_module::ResolutionHost,
    tsrs_tsoptions::{ParseConfigHost, ParsedCommandLine, get_parsed_command_line_of_config_file, new_parsed_command_line},
    tsrs_vfs::{FS, bundled, osvfs, wrapvfs},
};

pub(super) struct Host<'a>(pub(super) &'a str);

impl ResolutionHost for Host<'_> {
    fn fs(&self) -> &dyn FS {
        osvfs::fs()
    }

    fn get_current_directory(&self) -> &str {
        self.0
    }
}

impl ParseConfigHost for Host<'_> {
    fn fs(&self) -> &dyn FS {
        osvfs::fs()
    }

    fn get_current_directory(&self) -> &str {
        self.0
    }
}

pub(super) fn defaults() -> P<CompilerOptions> {
    P::new(CompilerOptions {
        strict: Tristate::True,
        jsx: JsxEmit::REACT_JSX,
        target: ScriptTarget::ES_NEXT,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        ..Default::default()
    })
}

fn config(root: &str, entry: &str, roots: Vec<String>) -> Result<ParsedCommandLine> {
    let file = format!("{root}/tsconfig.json");
    if !is_declaration_file_name(entry) && osvfs::fs().file_exists(&file) {
        let (parsed, errors) = get_parsed_command_line_of_config_file(&file, None, None, &Host(root), None);
        if let Some(error) = errors.first() {
            bail!("invalid {file}: {}", error.localize());
        }
        let parsed = parsed.with_context(|| format!("cannot read {file}"))?;
        if let Some(error) = parsed.get_config_file_parsing_diagnostics().first() {
            bail!("invalid {file}: {}", error.localize());
        }
        return Ok(parsed.with_file_names(roots));
    }
    Ok(new_parsed_command_line(defaults(), roots, Vec::new(), ComparePathsOptions {
        current_directory: root.into(),
        use_case_sensitive_file_names: !cfg!(windows),
    }))
}

pub(super) fn compiler_host(root: &str, overrides: wrapvfs::Replacements) -> Arc<dyn CompilerHost> {
    let fs = Arc::new(bundled::wrap_fs(wrapvfs::wrap(osvfs::fs(), overrides)));
    new_cached_fs_compiler_host(root, fs, &bundled::default_lib_path(), None, None, None)
}

/// All symbols and types in a query belong to the same checker.
pub struct Session {
    pub package: Package,
    pub(super) program: &'static Program,
    pub checker: CheckerHandle,
    pub module: P<Symbol>,
    pub(super) queries: generic::Queries,
    pub(super) sources: OnceCell<Vec<P<Node>>>,
}

impl Session {
    pub fn open(package: Package, addresses: &[String]) -> Result<Self> {
        let entry = package.entry()?;
        let mut roots = vec![entry.to_owned()];
        let (queries, overrides) = generic::prepare(addresses, entry, &mut roots);
        let options = config(&package.root, entry, roots)?;
        let host = compiler_host(&package.root, overrides);
        let context = Context::default();
        let program = new_program(&context, ProgramOptions::new(P::new(options), host)).map_err(|e| anyhow!(e.to_string()))?;
        let file = program.get_source_file(entry).with_context(|| format!("cannot load {entry}"))?;
        let mut checker = program.get_type_checker(&context);
        let module = checker.get_symbol_at_location_exported(file.as_node()).with_context(|| format!("{entry} is not a module"))?;
        Ok(Self { package, program, checker, module, queries, sources: OnceCell::new() })
    }

    pub fn identity(&self) -> Option<String> {
        let versioned = |root: &str| {
            let manifest = self.program.get_package_json_info(&format!("{root}/package.json"))?.contents?;
            let name = manifest.name.get_value()?;
            let version = manifest.version.get_value()?;
            Some(format!("{name}@{version}"))
        };
        let runtime = self.package.runtime.as_deref().and_then(versioned);
        let types = versioned(&self.package.root);
        match (runtime, types, self.package.indirect) {
            (Some(package), Some(types), false) => Some(format!("{package} ({types})")),
            (Some(package), Some(types), true) => Some(format!("{package} ({types}, resolved indirectly)")),
            (runtime, types, false) => runtime.or(types),
            (runtime, types, true) => {
                let name = tsrs_module::parse_package_name(&self.package.name).0;
                Some(format!("{} (resolved indirectly)", runtime.or(types).as_deref().unwrap_or(name)))
            }
        }
    }

    pub fn owns(&self, file: &str) -> bool {
        file.strip_prefix(&self.package.root).is_some_and(|rest| rest.starts_with('/') && !rest.starts_with("/node_modules/"))
            && !self.queries.values().any(|q| q.as_deref().is_ok_and(|path| path == file))
    }
}
