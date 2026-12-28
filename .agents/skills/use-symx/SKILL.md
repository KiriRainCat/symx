---
name: use-symx
description: Use when exploring or debugging TypeScript APIs in dependencies or workspace packages, before searching node_modules or reading source.
---

Use `symx` to inspect API signatures, props, callbacks, namespaces, declarations, and JSDoc before searching `node_modules` or reading source.

Run from the consuming package using the exact package name or subpath from the import.

- Read declarations and members: `symx read @base-ui/react Button Button.Props`
- Inspect nested members: `symx read @tanstack/react-router LinkOptions.to`
- Instantiate generics: `symx read react 'ComponentProps<"button">.type'`
- Narrow unions: `symx read @daypicker/react 'Extract<DayPickerProps, { mode: "range" }>.onSelect'`
- Inspect callback arguments: `symx read @daypicker/react 'Parameters<NonNullable<PropsRange["onSelect"]>>.0'`
- List members or exports: `symx list @base-ui/react Button.Props | rg -i native` / `symx list react | rg 'State|Reducer'`
- Locate declarations or packages: `symx path es-toolkit compact` / `symx path es-toolkit`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`

Query likely members directly before tracing aliases or inheritance.

Prefer qualified member paths (`Button.Props` over `ButtonProps`) to avoid ambiguity.

Batch related symbols in one `read` or `path` call. Partial failures retain successful results and exit 1.

Generic expressions can reference the entry's exports and TS globals. For unions, `list` shows only shared members.

Read source when resolution fails or declarations leave behavior unclear.
