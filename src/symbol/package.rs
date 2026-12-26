use {
    super::session::{Host, compiler_host, defaults},
    anyhow::{Context, Result, bail, ensure},
    std::{cell::LazyCell, collections::BTreeSet, env, fs, path::Path},
    tsrs_ast::{SourceFileParseOptions, is_external_module},
    tsrs_core::{
        ModuleKind, P,
        tspath::{has_ts_file_extension, normalize_slashes},
    },
    tsrs_module::{Resolver, ResolverOptions, new_resolver, packagejson::InfoCacheEntry, parse_package_name},
    tsrs_vfs::osvfs,
};

pub struct Package {
    pub name: String,
    pub(super) root: String,
    pub(super) runtime: Option<String>,
    pub(super) indirect: bool,
    entry: Option<String>,
}

fn entries_hint(name: &str) -> String {
    format!("hint: list entry points with `symx list {name} --entries`")
}

pub(super) fn subpath_hint(request: &str, scope: Option<P<InfoCacheEntry>>) -> Option<String> {
    let exports = &scope?.contents?.exports;
    if exports.is_subpaths() {
        for (key, target) in exports.as_object() {
            if key.starts_with("./") && key != "./package.json" && !target.is_falsy() {
                return Some(entries_hint(parse_package_name(request).0));
            }
        }
    }
    None
}

impl Package {
    pub fn entries(name: &str) -> Result<Vec<String>> {
        ensure!(parse_package_name(name).1.is_empty(), "--entries requires a package name without a subpath");
        let package = Self::locate(name)?;
        let entries = package.discover()?;
        ensure!(!entries.is_empty(), "no TypeScript entries for {name:?}");
        Ok(entries)
    }

    fn discover(&self) -> Result<Vec<String>> {
        let cwd = real(&env::current_dir()?);
        let host = Host(&cwd);
        let resolver = new_resolver(ResolverOptions::new(&host, defaults()));
        let mut names = BTreeSet::new();
        if self.entry.is_some() {
            names.insert(self.name.clone());
        }
        if let Some(scope) = resolver.get_package_scope_for_path(&self.root)
            && let Some(entries) = resolver.get_entrypoints_from_package_json_info(scope, &self.name, false)
        {
            names.extend(entries.into_iter().map(|entry| entry.module_specifier));
        }

        let compiler = compiler_host(&self.root, Default::default());
        // Only retry importers that can see this package, once per distinct installation.
        let dirs: LazyCell<Vec<String>, _> = LazyCell::new(|| {
            let mut seen = BTreeSet::new();
            dependencies(&cwd).into_iter().filter(|dir| installed(dir, &self.name).is_some_and(|p| seen.insert(p))).collect()
        });
        // Recheck conditions and wildcard exclusions before parsing each entry in isolation.
        names.retain(|name| {
            let file = resolve(&resolver, name, &cwd)
                .or_else(|| unique(name, dirs.iter().filter_map(|dir| resolve(&resolver, name, dir))).ok().flatten());
            let Some(file_name) = file else { return false };
            has_ts_file_extension(&file_name)
                && Path::new(&file_name).starts_with(&self.root)
                && compiler.get_source_file(SourceFileParseOptions { file_name, ..Default::default() }).is_some_and(is_external_module)
        });
        Ok(names.into_iter().collect())
    }

    pub fn directory(&self) -> &str {
        self.runtime.as_deref().unwrap_or(&self.root)
    }

    pub(super) fn entry(&self) -> Result<&str> {
        if let Some(entry) = &self.entry {
            return Ok(entry);
        }

        let name = &self.name;
        if parse_package_name(name).1.is_empty() {
            let entries = self.discover()?;
            match entries.len() {
                0 => {}
                1..=8 => bail!("no TypeScript root entry for {name:?}\n\nAvailable entries:\n  {}", entries.join("\n  ")),
                count => bail!("no TypeScript root entry for {name:?} ({count} entries)\n{}", entries_hint(name)),
            }
        } else {
            let host = Host(&self.root);
            let resolver = new_resolver(ResolverOptions::new(&host, defaults()));
            if let Some(hint) = subpath_hint(name, resolver.get_package_scope_for_path(&self.root)) {
                bail!("no declaration or source entry for {name:?}\n{hint}");
            }
        }
        bail!("no declaration or source entry for {name:?}")
    }

    pub fn locate(request: &str) -> Result<Self> {
        let (name, subpath) = parse_package_name(request);
        ensure!(
            !request.starts_with(['.', '#'])
                && !request.contains(['\\', ':'])
                && (!name.starts_with('@') || (name.contains('/') && !name.starts_with("@/")))
                && !request.split('/').any(|s| matches!(s, "" | "." | "..")),
            "invalid package specifier {request:?}"
        );

        let cwd = real(&env::current_dir()?);
        let host = Host(&cwd);
        let resolver = new_resolver(ResolverOptions::new(&host, defaults()));
        let mut directory = installed(&cwd, name);
        let mut file = resolve(&resolver, request, &cwd);
        let mut indirect = false;

        if file.is_none() {
            // Isolated installations can expose a dependency only through its importer.
            let dirs = dependencies(&cwd);
            file = unique(request, dirs.iter().filter_map(|dir| resolve(&resolver, request, dir)))?;
            indirect = file.is_some();
            if file.is_none() && directory.is_none() {
                directory = unique(name, dirs.iter().filter_map(|dir| installed(dir, name)))?;
            }
        }

        if file.is_none()
            && directory.is_none()
            && let Some(scope) = resolver.get_package_scope_for_path(&cwd)
            && let Some(manifest) = scope.contents
            && manifest.name.get_value().is_some_and(|current| current == name)
        {
            directory = Some(scope.package_directory.to_owned());
        }

        if file.is_none() && !subpath.is_empty() && directory.is_none() {
            directory = resolve(&resolver, name, &cwd).as_deref().and_then(owner);
        }

        let root =
            file.as_deref().and_then(owner).or(directory.clone()).with_context(|| format!("cannot resolve package {name:?} from {cwd}"))?;

        if file.is_none() && !subpath.is_empty() {
            if let Some(hint) = subpath_hint(name, resolver.get_package_scope_for_path(&root)) {
                bail!("cannot resolve entry {request:?} from {cwd}\n{hint}");
            }
            bail!("cannot resolve entry {request:?} from {cwd}");
        }

        let runtime = if root.contains("/node_modules/@types/") && !name.starts_with("@types/") { directory } else { None };
        let entry = file.filter(|file| has_ts_file_extension(file));

        Ok(Self { name: request.to_string(), root, runtime, indirect, entry })
    }
}

fn real(path: &Path) -> String {
    osvfs::fs().realpath(&normalize_slashes(&path.to_string_lossy()))
}

fn resolve(resolver: &dyn Resolver, request: &str, dir: &str) -> Option<String> {
    let (file, _) = resolver.resolve_module_name_from_directory(request, dir, ModuleKind::ES_NEXT).ok()?;
    file.is_resolved().then(|| osvfs::fs().realpath(file.resolved_file_name))
}

fn owner(file: &str) -> Option<String> {
    Path::new(file).parent()?.ancestors().find(|p| p.join("package.json").is_file()).map(real)
}

fn installed(cwd: &str, name: &str) -> Option<String> {
    Path::new(cwd).ancestors().map(|p| p.join("node_modules").join(name)).find(|p| p.join("package.json").is_file()).map(|p| real(&p))
}

fn unique(name: &str, hits: impl Iterator<Item = String>) -> Result<Option<String>> {
    let mut files: BTreeSet<_> = hits.collect();

    if files.len() > 1 {
        bail!("ambiguous package {name:?}: {}", files.into_iter().collect::<Vec<_>>().join(", "));
    }

    Ok(files.pop_first())
}

fn dependencies(cwd: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    let Ok(items) = fs::read_dir(Path::new(cwd).join("node_modules")) else {
        return dirs;
    };

    for item in items.flatten() {
        let name = item.file_name();
        let name = name.to_string_lossy();

        if name.starts_with('@') {
            if let Ok(children) = fs::read_dir(item.path()) {
                dirs.extend(children.flatten().map(|p| real(&p.path())));
            }
        } else if !name.starts_with('.') && item.path().is_dir() {
            dirs.push(real(&item.path()));
        }
    }

    dirs
}
