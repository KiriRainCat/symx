# symx

A CLI for exploring TypeScript APIs in installed dependencies and workspace packages.

See the [use-symx skill](.agents/skills/use-symx/SKILL.md) for coding agents.

## Installation

Download a binary from [GitHub Releases](https://github.com/KiriRainCat/symx/releases) or build from source.

```sh
cargo install --locked --git https://github.com/KiriRainCat/symx
```

## Get Started

Run from the consuming package using the package name or subpath from your import.

```sh
symx list @base-ui/react | rg Button
symx read @base-ui/react Button Button.Props
symx list @base-ui/react Button.Props | rg -i native
symx read @base-ui/react Button.Props.nativeButton
symx path @base-ui/react Button
```

Quote generic expressions in the shell.

```sh
symx read react 'ComponentProps<"button">.type'
symx path react 'ComponentProps<"button">.type'
symx read @daypicker/react 'Extract<DayPickerProps, { mode: "range" }>.onSelect'
```

In a monorepo, query workspace packages from the consuming app.

```sh
cd apps/web
symx read @repo/ui Button
```

## Development

```sh
cargo +nightly fmt
cargo clippy
cargo build
```
