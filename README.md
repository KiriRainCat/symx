# symx

`symx` is a single-binary CLI for exploring TypeScript APIs from a terminal or a coding agent. It uses the TypeScript checker in `tsrs` to resolve exports, signatures and members.

## Installation

Download the archive for your platform from the [releases page](https://github.com/KiriRainCat/symx), or build from source.

```sh
cargo install --locked --git https://github.com/KiriRainCat/symx
```

## Usage

```sh
symx list <pkg>
symx read <pkg> <symbol>...
symx path <pkg> [symbol...]
```

Run these commands from a project that has the package installed. Use a package name or subpath for installed declarations. Use `.` or a directory path to read a local package. Local packages prefer `src/index.ts`, `.tsx`, `.mts` or `.cts` with the package's `tsconfig.json`, then fall back to a declaration entry.

```sh
symx list react | rg 'useState|useReducer'
symx read react useState Dispatch
symx read @base-ui/react/button Button.Props
symx path react
symx path react useState
```

`list` prints one row per public export with its kind, name and available summary or re-export source.

`read` prints TypeScript fragments with JSDoc and one level of namespace members. Follow a dotted name to inspect a member or inherited field. Reading a type alias keeps its original definition and can show one underlying local declaration. Follow external references such as `import("vite").UserConfig` with `symx read vite UserConfig`.

```sh
symx list .
symx read . Button Dialog.Popup
symx read . Button.Props Button.Props.variant
symx path . Button.Props.variant
```

Public exports take precedence. If a name only exists inside the package, `read` marks a unique match with `// not exported from …`. Ambiguous matches report the candidate files. Lookup is limited to files loaded from the entry point.

`path` prints the package directory, or absolute `file:line` locations for symbols. For packages with separate `@types` declarations, the directory belongs to the runtime package when installed.

Batch queries share a checker and print successful results in argument order. Errors go to stderr and set a nonzero exit status.

## Development

```sh
cargo +nightly fmt
cargo clippy --locked -- -D warnings
cargo build --release --locked
```
