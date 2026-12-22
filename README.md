# symx

A CLI for exploring TypeScript APIs in local packages and installed dependencies.

See the [use-symx skill](.agents/skills/use-symx/SKILL.md) for coding agents.

## Installation

Download a binary from [release](https://github.com/KiriRainCat/symx/releases) or build from source.

```sh
cargo install --locked --git https://github.com/KiriRainCat/symx
```

## Get Started

Inspect Button props in a project with `@base-ui/react` installed.

```sh
symx list @base-ui/react | rg 'Button'
symx read @base-ui/react Button Button.Props
symx read @base-ui/react Button.Props.nativeButton
symx path @base-ui/react Button
```

For local packages, use `.` or a directory path.

## Development

```sh
cargo +nightly fmt
cargo clippy
cargo build
```
