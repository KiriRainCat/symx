---
name: use-symx
description: Use when looking up TypeScript exports, types, props, signatures, JSDoc, or declarations in npm/local packages.
---

Run from the consuming package. Pass the exact import specifier for dependencies, or a directory path (including `.`) for local source.

- Discover exports: `symx list react | rg 'State|Reducer'` (or `symx list .`)
- Read known symbols together: `symx read @base-ui/react Button Button.Props`
- Inspect a specific prop: `symx read @base-ui/react Button.Props.nativeButton`
- Follow `import("vite").UserConfig`: `symx read vite UserConfig`
- Locate a declaration: `symx path react useState`
- Locate a package: `symx path es-toolkit`

`symx read` also finds unexported types.
