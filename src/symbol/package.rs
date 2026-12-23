use {
    super::session::{Host, defaults},
    anyhow::{Context, Result, bail, ensure},
    serde::Deserialize,
    std::{collections::BTreeSet, env, fs, path::Path},
    tsrs_core::{
        ModuleKind,
        tspath::{has_ts_file_extension, is_declaration_file_name, normalize_slashes},
    },
    tsrs_module::{Resolver, ResolverOptions, new_resolver, parse_package_name},
    tsrs_vfs::osvfs,
};

#[derive(Deserialize)]
struct Manifest {
    name: Option<String>,
    types: Option<String>,
    typings: Option<String>,
}

pub struct Package {
    pub(super) name: String,
    pub(super) root: String,
    runtime: Option<String>,
    entry: Option<String>,
}

impl Package {
    pub fn directory(&self) -> &str {
        self.runtime.as_deref().unwrap_or(&self.root)
    }

    pub(super) fn entry(&self) -> Result<&str> {
        self.entry.as_deref().with_context(|| format!("no declaration or source entry for {:?}", self.name))
    }

    pub fn locate(request: &str) -> Result<Self> {
        let cwd = real(&env::current_dir()?);
        let host = Host(&cwd);
        let resolver = new_resolver(ResolverOptions::new(&host, defaults()));

        if request.starts_with('.') || Path::new(request).is_absolute() {
            let root = real(&Path::new(&cwd).join(request));
            return Self::local(root, &resolver);
        }

        let (name, subpath) = parse_package_name(request);
        ensure!(
            !name.is_empty() && (!name.starts_with('@') || name.contains('/')) && !request.split('/').any(|s| matches!(s, "" | "." | "..")),
            "invalid package specifier {request:?}"
        );

        let mut directory = installed(&cwd, name);
        let mut file = resolve(&resolver, request, &cwd);

        if file.is_none() {
            // Isolated installations can expose a dependency only through its importer.
            let dirs = dependencies(&cwd);
            file = unique(request, dirs.iter().filter_map(|dir| resolve(&resolver, request, dir)))?;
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

        if file.is_none() && !subpath.is_empty() && (directory.is_some() || resolve(&resolver, name, &cwd).is_some()) {
            bail!("cannot resolve entry {request:?} from {cwd}");
        }

        let root =
            file.as_deref().and_then(owner).or(directory.clone()).with_context(|| format!("cannot resolve package {name:?} from {cwd}"))?;

        let runtime = if root.contains("/node_modules/@types/") && !name.starts_with("@types/") { directory } else { None };
        let entry = file.filter(|file| has_ts_file_extension(file));

        Ok(Self { name: request.to_string(), root, runtime, entry })
    }

    fn local(root: String, resolver: &dyn Resolver) -> Result<Self> {
        let manifest_path = format!("{root}/package.json");
        let manifest: Manifest =
            serde_json::from_str(&fs::read_to_string(&manifest_path).with_context(|| format!("cannot read {manifest_path}"))?)
                .with_context(|| format!("invalid {manifest_path}"))?;

        let name = manifest.name.unwrap_or_else(|| root.clone());
        let source =
            ["ts", "tsx", "mts", "cts"].into_iter().map(|ext| format!("{root}/src/index.{ext}")).find(|file| Path::new(file).is_file());

        let entry = source
            .or_else(|| resolve(resolver, &name, &root).filter(|file| is_declaration_file_name(file) && Path::new(file).starts_with(&root)))
            .or_else(|| {
                let file = Path::new(&root).join(manifest.types.or(manifest.typings)?);
                file.is_file().then(|| real(&file))
            });

        Ok(Self { name, root, runtime: None, entry })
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
