---
name: use-symx
description: Use when looking up TypeScript symbols, including exports, types, props, signatures, JSDoc, and declarations in npm/local packages.
---

Run from the consuming package. Use the exact import specifier for dependencies or a package directory (including `.`) for local source.

Prefer `symx` over manually searching package source or declaration files for symbol lookups.

- Discover exports: `symx list react | rg 'State|Reducer'` (or `symx list .`)
- Read known symbols together: `symx read @base-ui/react Button Button.Props`
- Inspect nested members: `symx read @base-ui/react Button.Props.nativeButton`
- Query members directly before tracing aliases or inheritance: `symx read @tanstack/react-router LinkOptions.to`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`
- Locate a declaration: `symx path react useState`
- Locate a package: `symx path es-toolkit`

`read` and `path` also resolve unexported names within the target package's loaded declaration/source files for the specified entry point.

> Resolved types may differ from those in applications that augment the package's declarations.
