---
name: use-symx
description: Use when looking up TypeScript exports, declarations, types, props, signatures, or JSDoc in installed dependencies or workspace packages.
---

Prefer `symx` for cross-package API lookups.
Do not use `symx` to search implementation code or determine runtime behavior.

Run from the consuming package. Use the exact package name or subpath from the import.

- Discover exports: `symx list react | rg 'State|Reducer'`
- Batch related symbols: `symx read @base-ui/react Button Button.Props`
- Inspect nested or inherited members: `symx read @tanstack/react-router LinkOptions.to`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`
- Locate declarations: `symx path react useState`
- Locate packages: `symx path es-toolkit`

Query members directly before tracing aliases or inheritance.

Unexported symbols are searchable within loaded package files but cannot be imported from that entry.
Resolved types may differ when applications augment package declarations.
