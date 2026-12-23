---
name: use-symx
description: Use when looking up TypeScript exports, declarations, types, props, signatures, or JSDoc in installed dependencies or workspace packages.
---

Prefer `symx` for cross-package API lookups, not implementation or runtime behavior.

Run from the consuming package using the exact package name or subpath from the import.

- Discover exports: `symx list react | rg 'State|Reducer'`
- Batch symbols: `symx read @base-ui/react Button Button.Props`
- Inspect members: `symx read @tanstack/react-router LinkOptions.to`
- Instantiate generics: `symx read react 'ComponentProps<"button">.type'`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`
- Locate declarations: `symx path react useState`
- Locate packages: `symx path es-toolkit`

Query members directly before tracing aliases or inheritance. Unexported symbols are also readable within loaded package files.

Generic expressions support public names from the same entry, built-in utility types, and `typeof` on exported values.

Fall back to declarations or source when resolution fails or application-specific declaration augmentations matter.
