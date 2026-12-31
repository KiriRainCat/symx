use {
    super::{Package, package::subpath_hint},
    anyhow::{Context as _, Result, anyhow, bail},
    std::{cell::OnceCell, collections::HashMap, sync::Arc},
    tsrs_ast::{Node, Symbol},
    tsrs_compiler::{CheckerHandle, CompilerHost, Context, Program, ProgramOptions, new_cached_fs_compiler_host, new_program},
    tsrs_core::{
        CompilerOptions, JsxEmit, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::{ComparePathsOptions, is_declaration_file_name},
    },
    tsrs_module::ResolutionHost,
    tsrs_tsoptions::{ParseConfigHost, ParsedCommandLine, get_parsed_command_line_of_config_file, new_parsed_command_line},
    tsrs_vfs::{FS, bundled, osvfs},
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

fn config(root: &str, entry: &str) -> Result<ParsedCommandLine> {
    let roots = vec![entry.to_owned()];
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

pub(super) fn compiler_host(root: &str) -> Arc<dyn CompilerHost> {
    let fs = Arc::new(bundled::wrap_fs(osvfs::fs()));
    new_cached_fs_compiler_host(root, fs, &bundled::default_lib_path(), None, None, None)
}

/// All symbols and types in a query belong to the same checker.
pub struct Session {
    pub name: String,
    pub(super) root: String,
    pub program: &'static Program,
    pub checker: CheckerHandle,
    pub module: P<Symbol>,
    pub(super) queries: HashMap<String, Result<P<Symbol>, String>>,
    pub(super) sources: OnceCell<Vec<P<Node>>>,
}

impl Session {
    pub fn open(package: Package) -> Result<Self> {
        let entry = package.entry()?;
        let config = config(&package.root, entry)?;
        let host = compiler_host(&package.root);
        let mut options = ProgramOptions::new(P::new(config), host);
        options.use_source_of_project_reference = true;

        let context = Context::default();
        let program = new_program(&context, options).map_err(|e| anyhow!(e.to_string()))?;
        let file = program.get_source_file(entry).with_context(|| format!("cannot load {entry}"))?;
        let mut checker = program.get_type_checker(&context);
        let module = checker.get_symbol_at_location_exported(file.as_node()).with_context(|| format!("{entry} is not a module"))?;
        Ok(Self { name: package.name, root: package.root, program, checker, module, queries: HashMap::new(), sources: OnceCell::new() })
    }

    pub fn entry_hint(&self) -> Option<String> {
        let scope = self.program.get_package_json_info(&format!("{}/package.json", self.root));
        subpath_hint(&self.name, scope)
    }

    pub fn owns(&self, file: &str) -> bool {
        file.strip_prefix(&self.root).is_some_and(|rest| rest.starts_with('/') && !rest.starts_with("/node_modules/"))
    }
}
