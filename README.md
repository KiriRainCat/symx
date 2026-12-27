# symx

A CLI for exploring TypeScript APIs in installed dependencies and workspace packages.

See the [use-symx skill](.agents/skills/use-symx/SKILL.md) for coding agents.

## Installation

Download a binary from [release](https://github.com/KiriRainCat/symx/releases) or build from source.

```sh
cargo install --locked --git https://github.com/KiriRainCat/symx
```

## Get Started

Run from the consuming package and use the package name or subpath from your import.

```sh
symx list @base-ui/react | rg 'Button'
symx list @base-ui/react Button.Props | rg -i 'disabled'
symx read @base-ui/react Button Button.Props
symx read @base-ui/react Button.Props.nativeButton
symx path @base-ui/react Button
```

Quote generic expressions in the shell. Use `read` for the resulting type or a member, and `path` for a member's original declaration.

```sh
symx read react 'Pick<ComponentProps<"button">, "type" | "disabled">'
symx read react 'ComponentProps<"button">.type'
symx read @daypicker/react 'Extract<DayPickerProps, { mode: "range" }>.onSelect'
symx path react 'ComponentProps<"button">.type'
```

In a monorepo, query a shared workspace package from the app that uses it.

```sh
cd apps/web
symx list @repo/ui
symx read @repo/ui Button
```

## Development

```sh
cargo +nightly fmt
cargo clippy
cargo build
```
