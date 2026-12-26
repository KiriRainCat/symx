---
name: use-symx
description: Use when exploring or debugging TypeScript APIs in dependencies or workspace packages, before searching node_modules or reading source.
---

Use `symx read` to check API signatures, props, callbacks, and documented behavior before inspecting implementations.

Run from the consuming package using the exact package name or subpath from the import.

- Read declarations: `symx read @base-ui/react Button Button.Props`
- Inspect members: `symx read @tanstack/react-router LinkOptions.to`
- Instantiate generics: `symx read react 'ComponentProps<"button">.type'`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`
- Discover exports: `symx list react | rg 'State|Reducer'`
- Locate declarations: `symx path react useState`
- Locate packages: `symx path es-toolkit`

Query likely members directly before tracing aliases or inheritance.

Batch related symbols in one `read` or `path` call. Partial failures retain successful results and exit 1.

Unexported symbols are readable within loaded package files. A package marked `resolved indirectly` may not be directly importable.

Generic expressions support public names from the same entry, built-in utility types, and `typeof` on exported values.

Read source when resolution fails or declarations leave behavior unclear.
