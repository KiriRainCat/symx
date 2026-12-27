---
name: use-symx
description: Use when exploring or debugging TypeScript APIs in dependencies or workspace packages, before searching node_modules or reading source.
---

Use `symx read` to check API signatures, props, callbacks, and documented behavior before inspecting implementations.

Run from the consuming package using the exact package name or subpath from the import.

- Read declarations: `symx read @base-ui/react Button Button.Props`
- Inspect members: `symx read @tanstack/react-router LinkOptions.to`
- Instantiate generics: `symx read react 'ComponentProps<"button">.type'`
- Inspect callback arguments: `symx read @daypicker/react 'Parameters<NonNullable<PropsRange["onSelect"]>>.0'`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`
- Discover exports: `symx list react | rg 'State|Reducer'`
- Discover members: `symx list @base-ui/react Button.Props | rg -i 'disabled'`
- Locate declarations: `symx path react useState`
- Locate packages: `symx path es-toolkit`

Query likely members directly before tracing aliases or inheritance.

Batch related symbols in one `read` or `path` call. Partial failures retain successful results and exit 1.

Unexported symbols are readable within loaded package files.

Generic expressions can reference the entry's exports and TypeScript globals. Follow `import()` types with a separate package query.

Read source when resolution fails or declarations leave behavior unclear.
