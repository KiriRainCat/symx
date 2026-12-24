---
name: use-symx
description: Use when exploring or debugging TypeScript APIs in dependencies or workspace packages, before searching node_modules or reading source.
---

Check API declarations and JSDoc before reading dependency source.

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

Fall back to source when declarations are insufficient or resolution fails.
